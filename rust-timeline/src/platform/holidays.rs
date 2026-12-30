use crate::domain::rest_day::RestDayYearData;
use chrono::Utc;

pub trait HolidayService: Send + Sync {
    fn fetch_year(&self, region: &str, year: i32) -> Result<RestDayYearData, String>;
}

pub struct RemoteHolidayService;

impl HolidayService for RemoteHolidayService {
    fn fetch_year(&self, region: &str, year: i32) -> Result<RestDayYearData, String> {
        let (host, path) = request_target(region, year)?;
        let body = windows_get(host, &path)?;
        let fetched_at = Utc::now().to_rfc3339();
        let response = serde_json::from_slice(&body)
            .map_err(|error| format!("法定节假日服务返回了无效 JSON：{error}"))?;
        let data = if region == "CN" {
            RestDayYearData::from_china_response(year, &response, fetched_at)
        } else {
            RestDayYearData::from_nager_response(year, region.to_owned(), &response, fetched_at)
        };
        data.ok_or_else(|| format!("{region} {year} 年的节假日数据无法识别"))
    }
}

pub fn fetch_holiday_year(region: &str, year: i32) -> Result<RestDayYearData, String> {
    RemoteHolidayService.fetch_year(region, year)
}

fn request_target(region: &str, year: i32) -> Result<(&'static str, String), String> {
    if region.len() != 2
        || !region.bytes().all(|byte| byte.is_ascii_uppercase())
        || !(1..=9999).contains(&year)
    {
        return Err("法定节假日请求的地区或年份无效".into());
    }
    Ok(if region == "CN" {
        ("timor.tech", format!("/api/holiday/year/{year}"))
    } else {
        (
            "date.nager.at",
            format!("/api/v3/PublicHolidays/{year}/{region}"),
        )
    })
}

#[cfg(not(windows))]
fn windows_get(_host: &str, _path: &str) -> Result<Vec<u8>, String> {
    Err("本平台未启用法定节假日联网服务".into())
}

#[cfg(windows)]
use winhttp::get as windows_get;

#[cfg(windows)]
mod winhttp {
    use std::ffi::c_void;
    use std::io;
    use std::ptr::{NonNull, null, null_mut};
    use std::time::{Duration, Instant};

    type Internet = *mut c_void;
    const AUTOMATIC_PROXY: u32 = 4;
    const SECURE: u32 = 0x0080_0000;
    const STATUS_CODE: u32 = 19;
    const QUERY_NUMBER: u32 = 0x2000_0000;
    const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
    const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(
            agent: *const u16,
            access: u32,
            proxy: *const u16,
            bypass: *const u16,
            flags: u32,
        ) -> Internet;
        fn WinHttpSetTimeouts(
            handle: Internet,
            resolve: i32,
            connect: i32,
            send: i32,
            receive: i32,
        ) -> i32;
        fn WinHttpConnect(
            session: Internet,
            server: *const u16,
            port: u16,
            reserved: u32,
        ) -> Internet;
        fn WinHttpOpenRequest(
            connection: Internet,
            verb: *const u16,
            path: *const u16,
            version: *const u16,
            referer: *const u16,
            accept_types: *const *const u16,
            flags: u32,
        ) -> Internet;
        fn WinHttpSendRequest(
            request: Internet,
            headers: *const u16,
            header_length: u32,
            optional: *mut c_void,
            optional_length: u32,
            total_length: u32,
            context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(request: Internet, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            request: Internet,
            level: u32,
            name: *const u16,
            buffer: *mut c_void,
            buffer_length: *mut u32,
            index: *mut u32,
        ) -> i32;
        fn WinHttpReadData(
            request: Internet,
            buffer: *mut c_void,
            size: u32,
            read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(handle: Internet) -> i32;
    }

    struct Handle(NonNull<c_void>);

    impl Handle {
        fn new(handle: Internet, operation: &str) -> Result<Self, String> {
            NonNull::new(handle)
                .map(Self)
                .ok_or_else(|| last_error(operation))
        }

        fn ptr(&self) -> Internet {
            self.0.as_ptr()
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // Every non-null WinHTTP handle is owned by exactly one wrapper.
            unsafe { WinHttpCloseHandle(self.ptr()) };
        }
    }

    pub fn get(host: &str, path: &str) -> Result<Vec<u8>, String> {
        let started = Instant::now();
        let user_agent = wide(concat!("SuperTimelineRust/", env!("CARGO_PKG_VERSION")));
        let server = wide(host);
        let target = wide(path);
        let method = wide("GET");
        // All pointer arguments are NUL-terminated strings or documented null
        // defaults. The handle wrappers keep parent handles alive through I/O.
        let session = Handle::new(
            unsafe { WinHttpOpen(user_agent.as_ptr(), AUTOMATIC_PROXY, null(), null(), 0) },
            "创建节假日网络会话",
        )?;
        check(
            unsafe { WinHttpSetTimeouts(session.ptr(), 2500, 2500, 2500, 2500) },
            "设置节假日请求超时",
        )?;
        let connection = Handle::new(
            unsafe { WinHttpConnect(session.ptr(), server.as_ptr(), 443, 0) },
            "连接节假日服务",
        )?;
        let request = Handle::new(
            unsafe {
                WinHttpOpenRequest(
                    connection.ptr(),
                    method.as_ptr(),
                    target.as_ptr(),
                    null(),
                    null(),
                    null(),
                    SECURE,
                )
            },
            "创建节假日请求",
        )?;
        check(
            unsafe { WinHttpSendRequest(request.ptr(), null(), 0, null_mut(), 0, 0, 0) },
            "发送节假日请求",
        )?;
        ensure_time(started)?;
        check(
            unsafe { WinHttpReceiveResponse(request.ptr(), null_mut()) },
            "接收节假日响应",
        )?;
        let mut status = 0_u32;
        let mut length = std::mem::size_of::<u32>() as u32;
        check(
            unsafe {
                WinHttpQueryHeaders(
                    request.ptr(),
                    STATUS_CODE | QUERY_NUMBER,
                    null(),
                    (&mut status as *mut u32).cast(),
                    &mut length,
                    null_mut(),
                )
            },
            "读取节假日响应状态",
        )?;
        if status != 200 {
            return Err(format!("节假日服务返回 HTTP {status}"));
        }
        let mut body = Vec::new();
        let mut buffer = [0_u8; 8192];
        loop {
            ensure_time(started)?;
            let mut count = 0;
            // WinHTTP writes at most the buffer length and reports that count.
            check(
                unsafe {
                    WinHttpReadData(
                        request.ptr(),
                        buffer.as_mut_ptr().cast(),
                        buffer.len() as u32,
                        &mut count,
                    )
                },
                "读取节假日数据",
            )?;
            if count == 0 {
                break;
            }
            if body.len() + count as usize > MAX_BODY_BYTES {
                return Err("节假日服务响应过大".into());
            }
            body.extend_from_slice(&buffer[..count as usize]);
        }
        Ok(body)
    }

    fn check(result: i32, operation: &str) -> Result<(), String> {
        if result == 0 {
            Err(last_error(operation))
        } else {
            Ok(())
        }
    }

    fn last_error(operation: &str) -> String {
        format!("{operation}失败：{}", io::Error::last_os_error())
    }

    fn ensure_time(started: Instant) -> Result<(), String> {
        if started.elapsed() >= REQUEST_TIMEOUT {
            return Err("节假日请求超时".into());
        }
        Ok(())
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain([0]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holiday_urls_match_the_existing_services() {
        assert_eq!(
            request_target("CN", 2026).unwrap(),
            ("timor.tech", "/api/holiday/year/2026".into())
        );
        assert_eq!(
            request_target("TW", 2027).unwrap(),
            ("date.nager.at", "/api/v3/PublicHolidays/2027/TW".into())
        );
        assert!(request_target("../", 2026).is_err());
        assert!(request_target("CN", 0).is_err());
    }
}
