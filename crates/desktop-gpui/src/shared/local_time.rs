//! `new Date(ms).toLocaleString()`: an instant in the user's time zone and format.

/// `None` for a missing or unrepresentable instant.
pub fn date_time(ms: f64) -> Option<String> {
    if !ms.is_finite() || ms <= 0. || ms >= 253_402_300_800_000. {
        return None;
    }
    #[cfg(windows)]
    return local(ms as u64);
    #[cfg(not(windows))]
    return Some(utc(ms as u64));
}

/// The milliseconds of an RFC 3339 instant in UTC, such as `2026-12-24T14:38:43Z`.
pub fn parse_utc(value: &str) -> Option<f64> {
    let (date, time) = value.strip_suffix('Z')?.split_once('T')?;
    let mut date = date.split('-').map(str::parse::<u32>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let mut time = time.split('.').next()?.split(':').map(str::parse::<u32>);
    let (hour, minute, second) = (time.next()?.ok()?, time.next()?.ok()?, time.next()?.ok()?);
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    // Years are counted from March, so the leap day comes last.
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let days =
        365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day - 1 - 719_468;
    Some((f64::from(days) * 86_400. + f64::from(hour * 3600 + minute * 60 + second)) * 1000.)
}

#[cfg(windows)]
fn local(ms: u64) -> Option<String> {
    use std::ptr::null;
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, LOCALE_NOUSEROVERRIDE},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    };

    /// Reads a formatter's answer; its count includes the closing NUL.
    fn text(write: impl FnOnce(*mut u16, i32) -> i32) -> Option<String> {
        let mut buffer = [0u16; 128];
        let written = write(buffer.as_mut_ptr(), buffer.len() as i32);
        let length = usize::try_from(written).ok()?.checked_sub(1)?;
        String::from_utf16(buffer.get(..length)?).ok()
    }

    // 100ns intervals since 1601.
    let ticks = (ms + 11_644_473_600_000) * 10_000;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut universal = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: every pointer is to a live value, and a null zone means the current one.
    let converted = unsafe {
        FileTimeToSystemTime(&file, &mut universal) != 0
            && SystemTimeToTzSpecificLocalTime(null(), &universal, &mut local) != 0
    };
    if !converted {
        return None;
    }
    // The locale's own formats, as the web view prints them, not the user's edits.
    // SAFETY: a null locale is the user's default, and the buffer length is exact.
    let date = text(|buffer, size| unsafe {
        GetDateFormatEx(
            null(),
            DATE_SHORTDATE | LOCALE_NOUSEROVERRIDE,
            &local,
            null(),
            buffer,
            size,
            null(),
        )
    })?;
    // SAFETY: as above.
    let time = text(|buffer, size| unsafe {
        GetTimeFormatEx(null(), LOCALE_NOUSEROVERRIDE, &local, null(), buffer, size)
    })?;
    Some(format!("{date}, {time}"))
}

/// Without the platform's zone rules the instant is shown as UTC, and says so.
#[cfg(any(not(windows), test))]
fn utc(ms: u64) -> String {
    let seconds = ms / 1000;
    let rest = seconds % 86_400;
    // Days since 1970-01-01 as a Gregorian date, counted in 400-year eras from 1 March.
    let z = seconds / 86_400 + 719_468;
    let (era, day_of_era) = (z / 146_097, z % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_carries_its_year_and_a_missing_one_is_empty() {
        assert_eq!(date_time(0.), None);
        assert_eq!(date_time(f64::NAN), None);
        // Mid-year, so no time zone moves it out of 2024.
        let text = date_time(1_719_792_000_000.).unwrap_or_default();
        assert!(text.contains("24"), "{text}");
    }

    #[test]
    fn utc_instants_round_trip() {
        for (text, ms, shown) in [
            ("1970-01-01T00:00:00Z", 0, "1970-01-01 00:00 UTC"),
            (
                "2000-02-29T00:00:00Z",
                951_782_400_000,
                "2000-02-29 00:00 UTC",
            ),
            (
                "2023-12-31T23:59:59.5Z",
                1_704_067_199_000,
                "2023-12-31 23:59 UTC",
            ),
        ] {
            assert_eq!(parse_utc(text), Some(ms as f64));
            assert_eq!(utc(ms), shown);
        }
        for bad in ["yesterday", "2024-13-01T00:00:00Z", "2024-01-01T00:00:00"] {
            assert_eq!(parse_utc(bad), None, "{bad}");
        }
    }
}
