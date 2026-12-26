type Key = isize;
const ROOT: Key = 0x80000001u32 as i32 as isize;
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_NAME: &str = "FluxPad";
const LEGACY_APP_NAME: &str = "ALT Trackpad";

#[link(name = "advapi32")]
extern "system" {
    fn RegCreateKeyExW(
        root: Key,
        path: *const u16,
        reserved: u32,
        class: *mut u16,
        options: u32,
        access: u32,
        security: *const u8,
        key: *mut Key,
        disposition: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        key: Key,
        name: *const u16,
        reserved: u32,
        kind: u32,
        data: *const u8,
        size: u32,
    ) -> i32;
    fn RegDeleteValueW(key: Key, name: *const u16) -> i32;
    fn RegQueryValueExW(
        key: Key,
        name: *const u16,
        reserved: *mut u32,
        kind: *mut u32,
        data: *mut u8,
        size: *mut u32,
    ) -> i32;
    fn RegCloseKey(key: Key) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn open() -> Result<Key, String> {
    unsafe {
        let mut key = 0;
        let status = RegCreateKeyExW(
            ROOT,
            wide(RUN_KEY).as_ptr(),
            0,
            std::ptr::null_mut(),
            0,
            0x2001f,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        );
        if status == 0 {
            Ok(key)
        } else {
            Err(format!("Startup registry error {status}"))
        }
    }
}

pub fn enabled() -> bool {
    let Ok(key) = open() else { return false };
    unsafe {
        let mut size = 0;
        let ok = RegQueryValueExW(
            key,
            wide(APP_NAME).as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        ) == 0;
        RegCloseKey(key);
        ok
    }
}

pub fn set(on: bool) -> Result<(), String> {
    let key = open()?;
    let result = unsafe {
        let result = if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let value = wide(&format!("\"{}\" --tray", exe.display()));
            RegSetValueExW(
                key,
                wide(APP_NAME).as_ptr(),
                0,
                1,
                value.as_ptr() as _,
                (value.len() * 2) as u32,
            )
        } else {
            RegDeleteValueW(key, wide(APP_NAME).as_ptr())
        };
        if result == 0 || (!on && result == 2) {
            RegDeleteValueW(key, wide(LEGACY_APP_NAME).as_ptr());
        }
        RegCloseKey(key);
        result
    };
    if result == 0 || (!on && result == 2) {
        Ok(())
    } else {
        Err(format!("Startup registry error {result}"))
    }
}
