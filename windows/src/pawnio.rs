use std::ffi::c_void;

use windows_sys::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED,
    WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows_sys::Win32::System::IO::DeviceIoControl;

const AMD_FAMILY17_MODULE: &[u8] = include_bytes!("../vendor/AMDFamily17.bin");
const DEVICE_TYPE: u32 = 41_394;
const METHOD_BUFFERED: u32 = 0;
const FILE_ANY_ACCESS: u32 = 0;
const IOCTL_LOAD_BINARY: u32 = ctl_code(DEVICE_TYPE, 0x821, METHOD_BUFFERED, FILE_ANY_ACCESS);
const IOCTL_EXECUTE_FN: u32 = ctl_code(DEVICE_TYPE, 0x841, METHOD_BUFFERED, FILE_ANY_ACCESS);
const THM_TCON_CUR_TMP: u64 = 0x0005_9800;
const TEMP_RANGE_SEL_MASK: u32 = 0x8_0000;
const TEMP_TJ_SEL_MASK: u32 = 0x3_0000;

const fn ctl_code(device_type: u32, function: u32, method: u32, access: u32) -> u32 {
    (device_type << 16) | (access << 14) | (function << 2) | method
}

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *mut u16,
}

#[repr(C)]
struct ObjectAttributes {
    length: u32,
    root_directory: HANDLE,
    object_name: *const UnicodeString,
    attributes: u32,
    security_descriptor: *mut c_void,
    security_quality_of_service: *mut c_void,
}

#[repr(C)]
struct IoStatusBlock {
    status: isize,
    information: usize,
}

#[link(name = "ntdll")]
extern "system" {
    fn NtOpenFile(
        file_handle: *mut HANDLE,
        desired_access: u32,
        object_attributes: *const ObjectAttributes,
        io_status_block: *mut IoStatusBlock,
        share_access: u32,
        open_options: u32,
    ) -> i32;
}

pub struct PawnIo {
    device: HANDLE,
    pci_mutex: HANDLE,
}

impl PawnIo {
    pub fn open() -> Option<Self> {
        let mut path: Vec<u16> = "\\Device\\PawnIO\0".encode_utf16().collect();
        let device_name = UnicodeString {
            length: ((path.len() - 1) * 2) as u16,
            maximum_length: (path.len() * 2) as u16,
            buffer: path.as_mut_ptr(),
        };
        let attributes = ObjectAttributes {
            length: size_of::<ObjectAttributes>() as u32,
            root_directory: std::ptr::null_mut(),
            object_name: &device_name,
            attributes: 0,
            security_descriptor: std::ptr::null_mut(),
            security_quality_of_service: std::ptr::null_mut(),
        };
        let mut device = std::ptr::null_mut();
        let mut io_status = IoStatusBlock {
            status: 0,
            information: 0,
        };
        let status = unsafe {
            NtOpenFile(
                &mut device,
                GENERIC_READ | GENERIC_WRITE,
                &attributes,
                &mut io_status,
                7,
                0,
            )
        };
        if status < 0 || device.is_null() || device == INVALID_HANDLE_VALUE {
            return None;
        }

        let mut returned = 0_u32;
        let loaded = unsafe {
            DeviceIoControl(
                device,
                IOCTL_LOAD_BINARY,
                AMD_FAMILY17_MODULE.as_ptr().cast::<c_void>(),
                AMD_FAMILY17_MODULE.len() as u32,
                std::ptr::null_mut(),
                0,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        if loaded == 0 {
            unsafe { CloseHandle(device) };
            return None;
        }

        let mutex_name: Vec<u16> = "Global\\Access_PCI\0".encode_utf16().collect();
        let pci_mutex = unsafe { CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr()) };
        Some(Self { device, pci_mutex })
    }

    fn execute(&self, name: &str, input: &[u64], output: &mut [u64]) -> bool {
        let mut request = vec![0_u8; 32 + input.len() * 8];
        let name = name.as_bytes();
        let copy_len = name.len().min(31);
        request[..copy_len].copy_from_slice(&name[..copy_len]);
        for (index, value) in input.iter().enumerate() {
            request[32 + index * 8..40 + index * 8].copy_from_slice(&value.to_ne_bytes());
        }

        let mut returned = 0_u32;
        let succeeded = unsafe {
            DeviceIoControl(
                self.device,
                IOCTL_EXECUTE_FN,
                request.as_ptr().cast::<c_void>(),
                request.len() as u32,
                output.as_mut_ptr().cast::<c_void>(),
                (output.len() * 8) as u32,
                &mut returned,
                std::ptr::null_mut(),
            ) != 0
        };
        succeeded && returned as usize == output.len() * 8
    }

    fn read_smn(&self, offset: u64) -> Option<u32> {
        let mut output = [0_u64; 1];
        self.execute("ioctl_read_smn", &[offset], &mut output)
            .then(|| output[0] as u32)
    }

    pub fn amd_cpu_temperature(&self) -> Option<f32> {
        let locked = if self.pci_mutex.is_null() {
            false
        } else {
            let wait = unsafe { WaitForSingleObject(self.pci_mutex, 50) };
            wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED
        };
        let raw = self.read_smn(THM_TCON_CUR_TMP);
        if locked {
            unsafe { ReleaseMutex(self.pci_mutex) };
        }

        decode_tctl(raw?)
    }
}

fn decode_tctl(raw: u32) -> Option<f32> {
    let mut millidegrees = ((raw >> 21) * 125) as f32;
    if (raw & TEMP_RANGE_SEL_MASK) != 0 || (raw & TEMP_TJ_SEL_MASK) == TEMP_TJ_SEL_MASK {
        millidegrees -= 49_000.0;
    }
    let celsius = millidegrees / 1000.0;
    (celsius.is_finite() && (-20.0..=125.0).contains(&celsius)).then_some(celsius)
}

impl Drop for PawnIo {
    fn drop(&mut self) {
        unsafe {
            if !self.pci_mutex.is_null() {
                CloseHandle(self.pci_mutex);
            }
            if !self.device.is_null() && self.device != INVALID_HANDLE_VALUE {
                CloseHandle(self.device);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_numbers_match_pawnio_abi() {
        assert_eq!(IOCTL_LOAD_BINARY, 0xA1B2_2084);
        assert_eq!(IOCTL_EXECUTE_FN, 0xA1B2_2104);
    }

    #[test]
    fn decodes_amd_temperature_bits() {
        let raw_45c = 360_u32 << 21;
        assert_eq!(decode_tctl(raw_45c), Some(45.0));
        assert_eq!(decode_tctl(raw_45c | TEMP_RANGE_SEL_MASK), Some(-4.0));
        assert_eq!(decode_tctl(raw_45c | TEMP_TJ_SEL_MASK), Some(-4.0));
    }
}
