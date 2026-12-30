mod holidays;
mod location;
pub use holidays::{HolidayService, RemoteHolidayService, fetch_holiday_year};
pub use location::coordinates;
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

pub fn resolve_default_data_dir(
    exe_path: Option<&Path>,
    local_app_data: Option<&OsStr>,
    cwd: Option<&Path>,
) -> Result<PathBuf, String> {
    let exe_dir = exe_path.and_then(Path::parent).filter(|p| p.is_absolute());
    if let Some(dir) = exe_dir {
        let portable = dir.join("data");
        if portable.is_dir() {
            return Ok(portable);
        }
    }
    if let Some(app_data) = local_app_data.map(Path::new).filter(|p| p.is_absolute()) {
        return Ok(app_data.join("SuperTimeline"));
    }
    if let Some(dir) = exe_dir {
        return Ok(dir.join("data"));
    }
    if let Some(dir) = cwd.filter(|p| p.is_absolute()) {
        return Ok(dir.join("data"));
    }
    Err("无法确定默认本地数据目录，请使用 --data-dir 指定绝对路径".into())
}

pub fn default_data_dir() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().ok();
    let local_app_data = std::env::var_os("LOCALAPPDATA");
    let cwd = std::env::current_dir().ok();
    resolve_default_data_dir(exe.as_deref(), local_app_data.as_deref(), cwd.as_deref())
}

#[cfg(windows)]
pub fn system_locale() -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, capacity: i32) -> i32;
    }
    // The fixed buffer includes room for the terminator (LOCALE_NAME_MAX_LENGTH).
    let mut buffer = [0_u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
    (len > 1).then(|| String::from_utf16_lossy(&buffer[..len as usize - 1]))
}

#[cfg(not(windows))]
pub fn system_locale() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::resolve_default_data_dir;
    use std::{ffi::OsStr, fs};

    #[test]
    fn default_data_dir_prefers_portable_data_sibling_then_localappdata() {
        let temp = std::env::temp_dir().join(format!("st-path-test-{}", uuid::Uuid::new_v4()));
        let exe = temp.join("super-timeline.exe");
        let app_data = temp.join("LocalAppData");
        fs::create_dir_all(&temp).unwrap();

        // Without sibling `data/`, falls back to %LOCALAPPDATA%\SuperTimeline
        let chosen =
            resolve_default_data_dir(Some(&exe), Some(app_data.as_os_str()), Some(&temp)).unwrap();
        assert_eq!(chosen, app_data.join("SuperTimeline"));

        // Without %LOCALAPPDATA%, falls back to exe sibling `data/`
        let fallback = resolve_default_data_dir(Some(&exe), None::<&OsStr>, None).unwrap();
        assert_eq!(fallback, temp.join("data"));

        // When sibling `data/` exists, portable directory wins over %LOCALAPPDATA%
        fs::create_dir_all(temp.join("data")).unwrap();
        let portable =
            resolve_default_data_dir(Some(&exe), Some(app_data.as_os_str()), Some(&temp)).unwrap();
        assert_eq!(portable, temp.join("data"));

        let _ = fs::remove_dir_all(&temp);
    }
}
