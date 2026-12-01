use std::ffi::c_void;
use std::ptr;

use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM,
};
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
};

pub struct SingleInstance {
    handle: HANDLE,
}

impl SingleInstance {
    pub fn acquire() -> Option<Self> {
        Self::acquire_named("Local\\GCB200WindowsSingleInstance")
    }

    fn acquire_named(name: &str) -> Option<Self> {
        let name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let handle = CreateMutexW(ptr::null(), 1, name.as_ptr());
            if handle.is_null() {
                return None;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                return None;
            }
            Some(Self { handle })
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.handle);
            let _ = CloseHandle(self.handle);
        }
    }
}

struct WindowSearch {
    process_id: u32,
    title: Vec<u16>,
    hwnd: HWND,
}

pub fn remove_from_taskbar_soon(title: &'static str) {
    std::thread::spawn(move || {
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(60));
            delete_taskbar_tab(title);
        }
    });
}

pub fn delete_taskbar_tab(title: &str) -> bool {
    let Some(hwnd) = find_window(title) else {
        return false;
    };
    unsafe {
        let coinit = CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut object = ptr::null_mut();
        let created = CoCreateInstance(
            &CLSID_TASKBAR_LIST,
            ptr::null_mut(),
            CLSCTX_ALL,
            &IID_ITASKBAR_LIST,
            &mut object,
        );
        let mut deleted = false;
        if created >= 0 && !object.is_null() {
            let list = object as *mut ITaskbarList;
            let vtable = (*list).lpVtbl;
            deleted = ((*vtable).HrInit)(list) >= 0 && ((*vtable).DeleteTab)(list, hwnd) >= 0;
            ((*vtable).parent.Release)(object);
        }
        if coinit >= 0 {
            CoUninitialize();
        }
        deleted
    }
}

fn find_window(title: &str) -> Option<HWND> {
    let mut search = WindowSearch {
        process_id: std::process::id(),
        title: title.encode_utf16().collect(),
        hwnd: ptr::null_mut(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_window),
            &mut search as *mut WindowSearch as LPARAM,
        );
    }
    (!search.hwnd.is_null()).then_some(search.hwnd)
}

unsafe extern "system" fn enum_window(hwnd: HWND, param: LPARAM) -> i32 {
    let search = &mut *(param as *mut WindowSearch);
    let mut process_id = 0;
    GetWindowThreadProcessId(hwnd, &mut process_id);
    if process_id != search.process_id {
        return 1;
    }

    let len = GetWindowTextLengthW(hwnd);
    if len < 0 || len as usize != search.title.len() {
        return 1;
    }
    let mut text = vec![0_u16; len as usize + 1];
    let copied = GetWindowTextW(hwnd, text.as_mut_ptr(), len + 1);
    if copied == len && text[..len as usize] == search.title[..] {
        search.hwnd = hwnd;
        return 0;
    }
    1
}

#[allow(non_snake_case)]
#[repr(C)]
struct IUnknownVtbl {
    QueryInterface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    AddRef: unsafe extern "system" fn(*mut c_void) -> u32,
    Release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[allow(non_snake_case)]
#[repr(C)]
struct ITaskbarListVtbl {
    parent: IUnknownVtbl,
    HrInit: unsafe extern "system" fn(*mut ITaskbarList) -> HRESULT,
    AddTab: unsafe extern "system" fn(*mut ITaskbarList, HWND) -> HRESULT,
    DeleteTab: unsafe extern "system" fn(*mut ITaskbarList, HWND) -> HRESULT,
    ActivateTab: unsafe extern "system" fn(*mut ITaskbarList, HWND) -> HRESULT,
    SetActiveAlt: unsafe extern "system" fn(*mut ITaskbarList, HWND) -> HRESULT,
}

#[allow(non_snake_case)]
#[repr(C)]
struct ITaskbarList {
    lpVtbl: *const ITaskbarListVtbl,
}

const CLSID_TASKBAR_LIST: GUID = GUID::from_u128(0x56fdf344_fd6d_11d0_958a_006097c9a090);
const IID_ITASKBAR_LIST: GUID = GUID::from_u128(0x56fdf342_fd6d_11d0_958a_006097c9a090);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_instance_blocks_a_second_guard() {
        let name = format!("Local\\GCB200WindowsTest{}", std::process::id());
        let first = SingleInstance::acquire_named(&name).unwrap();
        assert!(SingleInstance::acquire_named(&name).is_none());
        drop(first);
        assert!(SingleInstance::acquire_named(&name).is_some());
    }

    #[test]
    fn taskbar_guids_match_windows() {
        assert_eq!(CLSID_TASKBAR_LIST.data1, 0x56fdf344);
        assert_eq!(IID_ITASKBAR_LIST.data1, 0x56fdf342);
    }
}
