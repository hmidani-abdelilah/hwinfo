use std::ffi::c_void;

use crate::core::model::Section;

const GENERIC_READ: u32 = 0x80000000;
const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_WRITE: u32 = 2;
const OPEN_EXISTING: u32 = 3;
const INVALID_HANDLE: *mut c_void = -1isize as *mut c_void;
const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D1400;
const SMART_RCV_DRIVE_DATA: u32 = 0x0007C088;
const IOCTL_STORAGE_PROTOCOL_COMMAND: u32 = 0x002D2C00;
const STORAGE_PROPERTY_ID_DEVICE_DESCRIPTOR: u32 = 0;
const STORAGE_QUERY_TYPE_STANDARD: u32 = 0;

const NVME_ADMIN_COMMAND_LOG_PAGE: u8 = 0x02;
const NVME_ADMIN_COMMAND_IDENTIFY: u8 = 0x06;
const NVME_ADMIN_COMMAND_GET_LOG: u8 = 0x02;

const PROTOCOL_DATA_NVME_ADMIN_COMMAND: u32 = 0x01;
#[allow(dead_code)]
const PROTOCOL_DATA_NVME_COMMAND: u32 = 0x02;

#[repr(C)]
#[allow(dead_code)]
struct StoragePropertyQuery {
    property_id: u32,
    query_type: u32,
    additional_parameters: [u8; 1],
}

#[repr(C)]
#[allow(dead_code)]
struct StorageDeviceDescriptor {
    version: u32,
    size: u32,
    device_type: u8,
    bus_type: u8,
    reserved0: u16,
    raw_properties_length: u32,
    raw_properties: [u8; 512],
}

#[repr(C)]
#[allow(dead_code)]
struct SendCmdInParams {
    buffer_size: u32,
    cmd_info: AtaPassThroughDirect,
    buffer_offset: u32,
}

#[repr(C)]
#[allow(dead_code)]
struct AtaPassThroughDirect {
    length: u16,
    ata_flags: u16,
    bytes_to_transfer: u16,
    data_ptr: *mut u8,
    target_id: u8,
    lun: u8,
    reserved0: u8,
    reserved1: u16,
    command_code: u8,
    reserved2: u32,
    timeout: u32,
}

#[repr(C)]
#[allow(dead_code)]
struct DriverStatus {
    driver_error: u8,
    ide_error: u8,
    ide_reg_offset: [u8; 8],
}

#[repr(C)]
#[allow(dead_code)]
struct SmartAttribute {
    id: u8,
    status_flags: u16,
    current_value: u8,
    worst_value: u8,
    raw_value: [u8; 6],
    reserved: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
#[allow(dead_code)]
struct StorageProtocolCommandHeader {
    version: u32,
    length: u32,
    protocol: u32,
    protocol_specific: u32,
    command_flags: u32,
    command_length: u32,
    status: u32,
    error_info_length: u32,
    data_transfer_length: u32,
    reserved1: u32,
    reserved2: [u32; 3],
    command_specific: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
#[allow(dead_code)]
struct NvmeAdminCommand {
    opc: u8,
    _reserved: u8,
    cid: u16,
    nsid: u32,
    cdw2: u32,
    cdw3: u32,
    metadata_ptr: u64,
    prp1: u64,
    prp2: u64,
    cdw10: u32,
    cdw11: u32,
    cdw12: u32,
    cdw13: u32,
    cdw14: u32,
    cdw15: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
#[allow(dead_code)]
struct NvmeSmartLog {
    critical_warning: u8,
    temperature: u16,
    available_spare: u8,
    spare_threshold: u8,
    percentage_used: u8,
    endu_estimate: [u8; 8],
    data_units_read: [u8; 16],
    data_units_written: [u8; 16],
    host_read_cmds: [u8; 16],
    host_write_cmds: [u8; 16],
    ctrl_busy_time: [u8; 16],
    power_cycles: [u8; 16],
    power_on_hours: [u8; 16],
    unsafe_shutdowns: [u8; 16],
    media_errors: [u8; 16],
    num_error_info_log: [u8; 16],
    warning_temp_time: u32,
    critical_comp_time: u32,
    thermal_mgmt_temp1: u16,
    thermal_mgmt_temp2: u16,
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct SmartInfo {
    pub health: String,
    pub temperature: Option<u32>,
    pub power_on_hours: Option<u64>,
    pub power_cycle_count: Option<u64>,
    pub reallocated_sectors: Option<u64>,
    pub current_pending_sectors: Option<u64>,
    pub udma_crc_errors: Option<u64>,
    pub model_family: Option<String>,
    pub device_model: Option<String>,
    pub serial: Option<String>,
    pub firmware: Option<String>,
    pub capacity: Option<String>,
    pub rotation_rate: Option<String>,
    pub sata_version: Option<String>,
    pub form_factor: Option<String>,
    pub trim_supported: Option<bool>,
    pub nvme_percentage_used: Option<f32>,
    pub nvme_available_spare: Option<f32>,
    pub nvme_data_units_read: Option<u64>,
    pub nvme_data_units_written: Option<u64>,
    pub nvme_power_cycles: Option<u64>,
    pub nvme_host_read_cmds: Option<u64>,
    pub nvme_host_write_cmds: Option<u64>,
    pub nvme_media_errors: Option<u64>,
    pub nvme_unsafe_shutdowns: Option<u64>,
    pub nvme_total_bytes_written: Option<u64>,
    pub nvme_warning_temp_threshold: Option<u32>,
    pub nvme_critical_temp_threshold: Option<u32>,
    pub nvme_warning_temp_time: Option<u32>,
    pub nvme_critical_temp_time: Option<u32>,
    pub nvme_max_power_w: Option<f32>,
    pub nvme_hmb_supported: Option<bool>,
    pub nvme_hmb_min_kb: Option<u32>,
    pub nvme_hmb_preferred_kb: Option<u32>,
    pub nvme_hmb_max_kb: Option<u32>,
    pub nvme_total_bytes_read: Option<u64>,
    pub nvme_version: Option<String>,
    pub nvme_ctrl_id: Option<u16>,
    pub nvme_controller: Option<String>,
}

unsafe extern "system" {
    fn CreateFileW(
        lpFileName: *const u16,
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

fn open_physical_drive(index: u32) -> *mut c_void {
    let path = format!("\\\\.\\PhysicalDrive{index}");
    let wide = to_wide(&path);
    unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    }
}

fn close_handle(h: *mut c_void) {
    if h != INVALID_HANDLE {
        unsafe {
            CloseHandle(h);
        }
    }
}

fn query_device_type(handle: *mut c_void) -> String {
    let mut query = StoragePropertyQuery {
        property_id: STORAGE_PROPERTY_ID_DEVICE_DESCRIPTOR,
        query_type: STORAGE_QUERY_TYPE_STANDARD,
        additional_parameters: [0],
    };
    let mut desc = StorageDeviceDescriptor {
        version: 1,
        size: std::mem::size_of::<StorageDeviceDescriptor>() as u32,
        device_type: 0xFF,
        bus_type: 0xFF,
        reserved0: 0,
        raw_properties_length: 0,
        raw_properties: [0; 512],
    };
    let mut bytes_returned: u32 = 0;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &mut query as *mut _ as *const c_void,
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            &mut desc as *mut _ as *mut c_void,
            std::mem::size_of::<StorageDeviceDescriptor>() as u32,
            &mut bytes_returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return "Unknown".into();
    }
    match desc.bus_type {
        0x00 => "SCSI",
        0x01 => "ATAPI",
        0x02 => "ATA",
        0x03 => "1394",
        0x04 => "SSA",
        0x05 => "Fibre Channel",
        0x06 => "USB",
        0x07 => "RAID",
        0x08 => "iSCSI",
        0x09 => "SAS",
        0x0A => "SATA",
        0x0B => "SD",
        0x0C => "MMC",
        0x0D => "Virtual",
        0x0E => "FileBackedVirtual",
        0x0F => "Spaces",
        0x10 => "NVMe",
        _ => "Other",
    }
    .to_string()
}

fn query_smart_via_ioctl(handle: *mut c_void) -> Option<SmartInfo> {
    let mut data_in = SendCmdInParams {
        buffer_size: 512 + std::mem::size_of::<DriverStatus>() as u32,
        cmd_info: AtaPassThroughDirect {
            length: std::mem::size_of::<AtaPassThroughDirect>() as u16,
            ata_flags: 4,
            bytes_to_transfer: 512,
            data_ptr: std::ptr::null_mut(),
            target_id: 0,
            lun: 0,
            reserved0: 0,
            reserved1: 0,
            command_code: 0xEC,
            reserved2: 0,
            timeout: 10000,
        },
        buffer_offset: 0,
    };

    let mut out_buf = vec![0u8; 512 + std::mem::size_of::<DriverStatus>() as usize + 256];
    data_in.cmd_info.data_ptr = out_buf.as_mut_ptr();

    let mut bytes_returned: u32 = 0;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            SMART_RCV_DRIVE_DATA,
            &data_in as *const _ as *const c_void,
            std::mem::size_of::<SendCmdInParams>() as u32,
            out_buf.as_mut_ptr() as *mut c_void,
            out_buf.len() as u32,
            &mut bytes_returned,
            std::ptr::null_mut(),
        )
    };

    if ok == 0 {
        return None;
    }

    let mut info = SmartInfo::default();
    let id_offset = std::mem::size_of::<AtaPassThroughDirect>();
    if id_offset + 512 <= out_buf.len() {
        let id_raw = &out_buf[id_offset..id_offset + 512];
        let model = String::from_utf8_lossy(&id_raw[54..94])
            .trim()
            .replace('\0', "");
        let fw = String::from_utf8_lossy(&id_raw[62..70])
            .trim()
            .replace('\0', "");
        let serial = String::from_utf8_lossy(&id_raw[20..40])
            .trim()
            .replace('\0', "");

        if !model.is_empty() {
            info.device_model = Some(model);
        }
        if !fw.is_empty() {
            info.firmware = Some(fw);
        }
        if !serial.is_empty() {
            info.serial = Some(serial);
        }
    }

    let smart_offset = id_offset + 512 + std::mem::size_of::<DriverStatus>();
    if smart_offset + 512 <= out_buf.len() {
        let smart_data = &out_buf[smart_offset..smart_offset + 512];
        let attr_size = std::mem::size_of::<SmartAttribute>();
        let attrs = smart_data.len() / attr_size;
        for i in 0..attrs {
            let off = i * attr_size;
            if off + attr_size > smart_data.len() {
                break;
            }
            let attr =
                unsafe { std::ptr::read(smart_data[off..].as_ptr() as *const SmartAttribute) };
            if attr.id == 0 {
                continue;
            }
            let raw_val = u64::from_le_bytes([
                attr.raw_value[0],
                attr.raw_value[1],
                attr.raw_value[2],
                attr.raw_value[3],
                attr.raw_value[4],
                attr.raw_value[5],
                0,
                0,
            ]);
            match attr.id {
                5 => info.reallocated_sectors = Some(raw_val),
                9 => info.power_on_hours = Some(raw_val),
                12 => info.power_cycle_count = Some(raw_val),
                194 => info.temperature = Some(raw_val as u32),
                197 => info.current_pending_sectors = Some(raw_val),
                199 => info.udma_crc_errors = Some(raw_val),
                _ => {}
            }
        }
        info.health = if info.reallocated_sectors.is_some_and(|v| v > 0)
            || info.current_pending_sectors.is_some_and(|v| v > 0)
        {
            "FAILED".into()
        } else {
            "PASSED".into()
        };
    }

    Some(info)
}

fn query_nvme_smart(handle: *mut c_void) -> Option<SmartInfo> {
    let mut id_buf = vec![0u8; 4096];
    {
        let hdr_size = std::mem::size_of::<StorageProtocolCommandHeader>() as u32;
        let cmd_size = std::mem::size_of::<NvmeAdminCommand>() as u32;

        let id_cmd = NvmeAdminCommand {
            opc: NVME_ADMIN_COMMAND_IDENTIFY,
            cdw10: 1,
            prp1: id_buf.as_ptr() as u64,
            ..Default::default()
        };

        let hdr = StorageProtocolCommandHeader {
            version: 1,
            length: (hdr_size + cmd_size) as u32,
            protocol: PROTOCOL_DATA_NVME_ADMIN_COMMAND,
            command_length: cmd_size,
            data_transfer_length: id_buf.len() as u32,
            ..Default::default()
        };

        let mut cmd_block = vec![0u8; hdr.length as usize];
        let hdr_bytes = unsafe {
            std::slice::from_raw_parts(
                &hdr as *const _ as *const u8,
                std::mem::size_of::<StorageProtocolCommandHeader>(),
            )
        };
        cmd_block[..hdr_bytes.len()].copy_from_slice(hdr_bytes);
        let cmd_bytes = unsafe {
            std::slice::from_raw_parts(
                &id_cmd as *const _ as *const u8,
                std::mem::size_of::<NvmeAdminCommand>(),
            )
        };
        let cmd_off = std::mem::size_of::<StorageProtocolCommandHeader>();
        if cmd_off + cmd_bytes.len() <= cmd_block.len() {
            cmd_block[cmd_off..cmd_off + cmd_bytes.len()].copy_from_slice(cmd_bytes);
        }

        let mut bytes_returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_STORAGE_PROTOCOL_COMMAND,
                cmd_block.as_ptr() as *const c_void,
                cmd_block.len() as u32,
                id_buf.as_mut_ptr() as *mut c_void,
                id_buf.len() as u32,
                &mut bytes_returned,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return None;
        }
    }

    let mut info = SmartInfo::default();
    let model = String::from_utf8_lossy(&id_buf[24..64]).trim().replace('\0', "");
    let serial = String::from_utf8_lossy(&id_buf[4..24]).trim().replace('\0', "");
    let fw = String::from_utf8_lossy(&id_buf[64..72]).trim().replace('\0', "");
    let nn = u16::from_le_bytes([id_buf[516], id_buf[517]]);
    if nn > 0 {
        info.nvme_data_units_read = Some(0);
        info.nvme_data_units_written = Some(0);
    }
    if !model.is_empty() {
        info.device_model = Some(model);
    }
    if !serial.is_empty() {
        info.serial = Some(serial);
    }
    if !fw.is_empty() {
        info.firmware = Some(fw);
    }

    if id_buf.len() >= 294 {
        let hmb_supported = (id_buf[275] & 0x01) != 0;
        info.nvme_hmb_supported = Some(hmb_supported);

        let hmb_min_pages = u32::from_le_bytes([
            id_buf[280], id_buf[281], id_buf[282], id_buf[283],
        ]);
        let hmb_pref_pages = u32::from_le_bytes([
            id_buf[284], id_buf[285], id_buf[286], id_buf[287],
        ]);
        let hmb_max_pages = u32::from_le_bytes([
            id_buf[288], id_buf[289], id_buf[290], id_buf[291],
        ]);
        info.nvme_hmb_min_kb = Some(hmb_min_pages * 4);
        info.nvme_hmb_preferred_kb = Some(hmb_pref_pages * 4);
        info.nvme_hmb_max_kb = Some(hmb_max_pages * 4);

        let max_power_centiw = u16::from_le_bytes([id_buf[292], id_buf[293]]);
        if max_power_centiw > 0 {
            info.nvme_max_power_w = Some(max_power_centiw as f32 / 100.0);
        }
    }

    if id_buf.len() >= 84 {
        let ver_raw = u32::from_le_bytes([id_buf[80], id_buf[81], id_buf[82], id_buf[83]]);
        let minor = (ver_raw >> 16) & 0xFF;
        let major = (ver_raw >> 8) & 0xFF;
        let micro = ver_raw & 0xFF;
        if major > 0 || minor > 0 {
            info.nvme_version = Some(format!("{major}.{minor}.{micro}"));
        }
    }
    if id_buf.len() >= 79 {
        let ctrl_id = u16::from_le_bytes([id_buf[77], id_buf[78]]);
        info.nvme_ctrl_id = Some(ctrl_id);
    }
    let controller_str = String::from_utf8_lossy(&id_buf[24..64]).trim().replace('\0', "");
    if !controller_str.is_empty() {
        info.nvme_controller = Some(controller_str);
    }

    let mut smart_buf = vec![0u8; 512];
    {
        let hdr_size = std::mem::size_of::<StorageProtocolCommandHeader>() as u32;
        let cmd_size = std::mem::size_of::<NvmeAdminCommand>() as u32;

        let log_cmd = NvmeAdminCommand {
            opc: NVME_ADMIN_COMMAND_GET_LOG,
            nsid: 0xFFFFFFFF,
            cdw10: (NVME_ADMIN_COMMAND_LOG_PAGE as u32) << 16,
            prp1: smart_buf.as_ptr() as u64,
            ..Default::default()
        };

        let hdr = StorageProtocolCommandHeader {
            version: 1,
            length: (hdr_size + cmd_size) as u32,
            protocol: PROTOCOL_DATA_NVME_ADMIN_COMMAND,
            command_length: cmd_size,
            data_transfer_length: smart_buf.len() as u32,
            ..Default::default()
        };

        let mut cmd_block = vec![0u8; hdr.length as usize];
        let hdr_bytes = unsafe {
            std::slice::from_raw_parts(
                &hdr as *const _ as *const u8,
                std::mem::size_of::<StorageProtocolCommandHeader>(),
            )
        };
        cmd_block[..hdr_bytes.len()].copy_from_slice(hdr_bytes);
        let cmd_bytes = unsafe {
            std::slice::from_raw_parts(
                &log_cmd as *const _ as *const u8,
                std::mem::size_of::<NvmeAdminCommand>(),
            )
        };
        let cmd_off = std::mem::size_of::<StorageProtocolCommandHeader>();
        if cmd_off + cmd_bytes.len() <= cmd_block.len() {
            cmd_block[cmd_off..cmd_off + cmd_bytes.len()].copy_from_slice(cmd_bytes);
        }

        let mut bytes_returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_STORAGE_PROTOCOL_COMMAND,
                cmd_block.as_ptr() as *const c_void,
                cmd_block.len() as u32,
                smart_buf.as_mut_ptr() as *mut c_void,
                smart_buf.len() as u32,
                &mut bytes_returned,
                std::ptr::null_mut(),
            )
        };
        if ok != 0 && smart_buf.len() >= std::mem::size_of::<NvmeSmartLog>() {
            let log = unsafe {
                std::ptr::read(smart_buf.as_ptr() as *const NvmeSmartLog)
            };
            info.temperature = Some(log.temperature as u32 - 273);
            info.nvme_percentage_used = Some(log.percentage_used as f32);
            info.nvme_available_spare = Some(log.available_spare as f32);
            info.nvme_power_cycles =
                Some(u64::from_le_bytes(unsafe { std::mem::transmute_copy(&log.power_cycles) }));
            info.nvme_host_read_cmds =
                Some(u64::from_le_bytes(unsafe { std::mem::transmute_copy(&log.host_read_cmds) }));
            info.nvme_host_write_cmds =
                Some(u64::from_le_bytes(unsafe { std::mem::transmute_copy(&log.host_write_cmds) }));
            info.nvme_media_errors =
                Some(u64::from_le_bytes(unsafe { std::mem::transmute_copy(&log.media_errors) }));
            info.nvme_unsafe_shutdowns =
                Some(u64::from_le_bytes(unsafe { std::mem::transmute_copy(&log.unsafe_shutdowns) }));
            let data_units_written_raw: u64 =
                u64::from_le_bytes(unsafe { std::mem::transmute_copy(&log.data_units_written) });
            info.nvme_total_bytes_written = Some(data_units_written_raw * 512_000);
            info.nvme_data_units_written = Some(data_units_written_raw);
            let data_units_read_raw: u64 =
                u64::from_le_bytes(unsafe { std::mem::transmute_copy(&log.data_units_read) });
            info.nvme_total_bytes_read = Some(data_units_read_raw * 512_000);
            info.nvme_data_units_read = Some(data_units_read_raw);
            let power_on_raw: u64 =
                u64::from_le_bytes(unsafe { std::mem::transmute_copy(&log.power_on_hours) });
            info.power_on_hours = Some(power_on_raw);
            info.nvme_warning_temp_time = Some(log.warning_temp_time);
            info.nvme_critical_temp_time = Some(log.critical_comp_time);

            if smart_buf.len() >= 190 {
                let warn_thresh_k = u16::from_le_bytes([smart_buf[186], smart_buf[187]]);
                let crit_thresh_k = u16::from_le_bytes([smart_buf[188], smart_buf[189]]);
                if warn_thresh_k > 0 && warn_thresh_k < 65535 {
                    info.nvme_warning_temp_threshold = Some(warn_thresh_k as u32 - 273);
                }
                if crit_thresh_k > 0 && crit_thresh_k < 65535 {
                    info.nvme_critical_temp_threshold = Some(crit_thresh_k as u32 - 273);
                }
            }

            info.health = if log.critical_warning & 0x07 != 0 {
                "FAILED".into()
            } else {
                "PASSED".into()
            };
            crate::log_info!(
                "NVMe SMART: health={}, temp={:?}°C, used={}% warn={} crit={}",
                &info.health,
                info.temperature,
                log.percentage_used,
                info.nvme_warning_temp_time.unwrap_or(0),
                info.nvme_critical_temp_time.unwrap_or(0)
            );
        }
    }

    Some(info)
}

pub fn smart_info_windows(drive_index: u32) -> Option<SmartInfo> {
    let handle = open_physical_drive(drive_index);
    if handle == INVALID_HANDLE {
        return None;
    }
    let bus_type = query_device_type(handle);
    let result = if bus_type == "NVMe" {
        query_nvme_smart(handle).or_else(|| {
            crate::log_debug!("NVMe IOCTL failed, falling back to ATA SMART");
            query_smart_via_ioctl(handle)
        })
    } else {
        query_smart_via_ioctl(handle)
    };
    close_handle(handle);
    result
}

pub fn enumerate_physical_drives() -> Vec<u32> {
    let mut drives = Vec::new();
    for i in 0..32 {
        let handle = open_physical_drive(i);
        if handle != INVALID_HANDLE {
            drives.push(i);
            close_handle(handle);
        }
    }
    drives
}

pub fn storage_bus_type(drive_index: u32) -> String {
    let handle = open_physical_drive(drive_index);
    if handle == INVALID_HANDLE {
        return "Unknown".into();
    }
    let bt = query_device_type(handle);
    close_handle(handle);
    bt
}

pub fn enrich_storage_section(sections: &mut [Section]) {
    let Some(storage) = sections
        .iter_mut()
        .find(|s| s.category == crate::core::model::Category::Storage)
    else {
        return;
    };

    let drives = enumerate_physical_drives();
    crate::log_info!("found {} physical drives via DeviceIoControl", drives.len());

    for &drive_idx in &drives {
        let bus_type = storage_bus_type(drive_idx);
        if bus_type == "Unknown" {
            continue;
        }
        let name = format!("PhysicalDrive{drive_idx}");
        let bus_label = if bus_type == "NVMe" {
            "NVMe SSD".to_string()
        } else {
            format!("Interface: {bus_type}")
        };
        storage.push(name.clone(), bus_label);

        if let Some(smart) = smart_info_windows(drive_idx) {
            crate::log_info!(
                "SMART: drive {} health={}, temp={:?}, hours={:?}, bus={}",
                drive_idx,
                &smart.health,
                smart.temperature,
                smart.power_on_hours,
                &bus_type
            );
            storage.push(format!("{name} SMART"), smart.health);
            if let Some(model) = &smart.device_model {
                storage.push(format!("{name} Model"), model.clone());
            }
            if let Some(temp) = smart.temperature {
                storage.push(format!("{name} Temp"), format!("{temp}\u{00B0}C"));
            }
            if let Some(hours) = smart.power_on_hours {
                storage.push(format!("{name} Power-On"), format!("{hours} h"));
            }
            if let Some(reallocated) = smart.reallocated_sectors {
                storage.push(format!("{name} Reallocated"), reallocated.to_string());
            }
            if let Some(pending) = smart.current_pending_sectors {
                storage.push(format!("{name} Pending Sectors"), pending.to_string());
            }
            if let Some(crc) = smart.udma_crc_errors {
                storage.push(format!("{name} CRC Errors"), crc.to_string());
            }
            if let Some(fw) = &smart.firmware {
                storage.push(format!("{name} Firmware"), fw.clone());
            }
            if let Some(serial) = &smart.serial {
                storage.push(format!("{name} Serial"), serial.clone());
            }
            if let Some(pct) = smart.nvme_percentage_used {
                storage.push(format!("{name} NVMe % Used"), format!("{pct:.1}%"));
            }
            if let Some(spare) = smart.nvme_available_spare {
                storage.push(format!("{name} NVMe Available Spare"), format!("{spare}%"));
            }
            if let Some(thresh) = smart.nvme_warning_temp_threshold {
                storage.push(
                    format!("{name} NVMe Temp Warning"),
                    format!("{thresh}\u{00B0}C"),
                );
            }
            if let Some(thresh) = smart.nvme_critical_temp_threshold {
                storage.push(
                    format!("{name} NVMe Temp Critical"),
                    format!("{thresh}\u{00B0}C"),
                );
            }
            if let Some(time) = smart.nvme_warning_temp_time
                && time > 0
            {
                storage.push(
                    format!("{name} NVMe Time > Warn Temp"),
                    format!("{time} min"),
                );
            }
            if let Some(time) = smart.nvme_critical_temp_time
                && time > 0
            {
                storage.push(
                    format!("{name} NVMe Time > Crit Temp"),
                    format!("{time} min"),
                );
            }
            if let Some(w) = smart.nvme_max_power_w {
                storage.push(
                    format!("{name} NVMe Max Power"),
                    format!("{:.2} W", w),
                );
            }
            if let Some(supported) = smart.nvme_hmb_supported {
                if supported {
                    let mut hmb_info = "Supported".to_string();
                    if let Some(min) = smart.nvme_hmb_min_kb {
                        hmb_info.push_str(&format!(" (min: {} KB", min));
                        if let Some(pref) = smart.nvme_hmb_preferred_kb {
                            hmb_info.push_str(&format!(", preferred: {} KB", pref));
                        }
                        if let Some(max) = smart.nvme_hmb_max_kb {
                            hmb_info.push_str(&format!(", max: {} KB", max));
                        }
                        hmb_info.push(')');
                    }
                    storage.push(format!("{name} HMB"), hmb_info);
                } else {
                    storage.push(format!("{name} HMB"), "Not Supported".to_string());
                }
            }
            if let Some(reads) = smart.nvme_host_read_cmds {
                storage.push(format!("{name} NVMe Host Read Cmds"), reads.to_string());
            }
            if let Some(writes) = smart.nvme_host_write_cmds {
                storage.push(format!("{name} NVMe Host Write Cmds"), writes.to_string());
            }
            if let Some(errs) = smart.nvme_media_errors {
                storage.push(format!("{name} NVMe Media Errors"), errs.to_string());
            }
            if let Some(shutdowns) = smart.nvme_unsafe_shutdowns {
                storage.push(format!("{name} NVMe Unsafe Shutdowns"), shutdowns.to_string());
            }
            if let Some(tbw_bytes) = smart.nvme_total_bytes_written {
                let tb = tbw_bytes as f64 / 1_000_000_000_000.0;
                storage.push(
                    format!("{name} NVMe Total Written"),
                    format!("{tb:.2} TB ({tbw_bytes} bytes)"),
                );
            }
            if let Some(tbr_bytes) = smart.nvme_total_bytes_read {
                let tb = tbr_bytes as f64 / 1_000_000_000_000.0;
                storage.push(
                    format!("{name} NVMe Total Read"),
                    format!("{tb:.2} TB ({tbr_bytes} bytes)"),
                );
            }
            if let Some(ref ver) = smart.nvme_version {
                storage.push(format!("{name} NVMe Version"), ver.clone());
            }
            if let Some(ctrl_id) = smart.nvme_ctrl_id {
                storage.push(
                    format!("{name} NVMe Controller ID"),
                    format!("{ctrl_id}"),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_wide_produces_null_terminated_utf16() {
        let w = to_wide("ABC");
        assert_eq!(w, vec![0x41, 0x42, 0x43, 0]);
    }

    #[test]
    fn enumerate_drives_returns_vec() {
        let drives = enumerate_physical_drives();
        assert!(drives.len() <= 32);
    }

    #[test]
    fn nvme_struct_size_fits_in_512() {
        assert!(std::mem::size_of::<NvmeSmartLog>() <= 512);
    }

    #[test]
    fn storage_protocol_command_header_size() {
        assert!(std::mem::size_of::<StorageProtocolCommandHeader>() >= 32);
    }
}
