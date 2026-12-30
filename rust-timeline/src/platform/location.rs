/// Fetch one Windows location fix on a background thread. Windows applies the
/// desktop app location permission and returns an error if access is denied.
#[cfg(windows)]
pub fn coordinates() -> Result<(f64, f64), String> {
    use windows::Devices::Geolocation::{Geolocator, PositionAccuracy, PositionStatus};
    use windows::Foundation::TimeSpan;
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // This guard is created only after RoInitialize succeeded on this thread.
            unsafe { RoUninitialize() };
        }
    }

    // Location is requested from a dedicated worker, so initialize its WinRT
    // apartment before activating the WinRT Geolocator class.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
        .map_err(|error| format!("无法初始化 Windows 定位服务：{error}"))?;
    let _apartment = Apartment;
    let position = (|| {
        let locator = Geolocator::new()?;
        if matches!(
            locator.LocationStatus()?,
            PositionStatus::Disabled | PositionStatus::NotAvailable
        ) {
            return Ok(None);
        }
        locator.SetDesiredAccuracy(PositionAccuracy::High)?;
        const TICKS_PER_SECOND: i64 = 10_000_000;
        let maximum_age = TimeSpan {
            Duration: 30 * TICKS_PER_SECOND,
        };
        let timeout = TimeSpan {
            Duration: 8 * TICKS_PER_SECOND,
        };
        let position = locator
            .GetGeopositionAsyncWithAgeAndTimeout(maximum_age, timeout)?
            .join()?;
        let point = position.Coordinate()?.Point()?.Position()?;
        Ok::<_, windows::core::Error>(Some((point.Latitude, point.Longitude)))
    })()
    .map_err(|error| format!("Windows 定位失败：{error}"))?;

    let (lat, lon) = position.ok_or("Windows 定位已关闭或不可用")?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return Err("Windows 定位返回了无效坐标".into());
    }
    Ok((lat, lon))
}

#[cfg(not(windows))]
pub fn coordinates() -> Result<(f64, f64), String> {
    Err("本平台未启用设备定位".into())
}
