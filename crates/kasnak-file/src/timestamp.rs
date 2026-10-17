//! Wall-clock timestamps for the manifest (RFC 3339, UTC).
//!
//! `std::time::SystemTime::now()` panics on `wasm32-unknown-unknown`, so the clock is only read
//! on native targets; on the web the caller falls back to timestamps stored in the design.

/// A UTC calendar date and time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UtcTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl UtcTime {
    /// Convert seconds since the Unix epoch (1970-01-01T00:00:00Z) to a calendar time.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn from_unix(secs: i64) -> UtcTime {
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        UtcTime {
            year,
            month,
            day,
            hour: (rem / 3600) as u32,
            minute: ((rem % 3600) / 60) as u32,
            second: (rem % 60) as u32,
        }
    }

    /// `YYYY-MM-DDTHH:MM:SSZ`.
    pub fn rfc3339(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }

    /// The same instant as a zip (MS-DOS) timestamp, if it is representable (1980..=2107).
    pub fn zip_datetime(&self) -> Option<zip::DateTime> {
        let year = u16::try_from(self.year).ok()?;
        zip::DateTime::from_date_and_time(
            year,
            self.month as u8,
            self.day as u8,
            self.hour as u8,
            self.minute as u8,
            self.second as u8,
        )
        .ok()
    }
}

/// Days since 1970-01-01 to a proleptic Gregorian `(year, month, day)`.
///
/// Works on 400-year cycles ("eras") of 146 097 days, with years starting on 1 March so the
/// leap day is the last day of the shifted year.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468; // shift the epoch to 0000-03-01
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097); // day of era [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // year of era [0, 399]
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // day of (March-based) year [0, 365]
    let mp = (5 * doy + 2) / 153; // March-based month [0, 11]
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Current UTC time, or `None` where no clock is available (WebAssembly).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn now_utc() -> Option<UtcTime> {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(d.as_secs()).ok().map(UtcTime::from_unix)
}

/// Current UTC time, or `None` where no clock is available (WebAssembly).
#[cfg(target_arch = "wasm32")]
pub(crate) fn now_utc() -> Option<UtcTime> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_dates() {
        assert_eq!(UtcTime::from_unix(0).rfc3339(), "1970-01-01T00:00:00Z");
        assert_eq!(UtcTime::from_unix(951_782_400).rfc3339(), "2000-02-29T00:00:00Z");
        assert_eq!(UtcTime::from_unix(1_792_195_199).rfc3339(), "2026-10-16T23:59:59Z");
        assert_eq!(UtcTime::from_unix(-86_400).rfc3339(), "1969-12-31T00:00:00Z");
        assert_eq!(UtcTime::from_unix(4_107_542_400).rfc3339(), "2100-03-01T00:00:00Z");
    }

    #[test]
    fn zip_range() {
        assert!(UtcTime::from_unix(0).zip_datetime().is_none()); // before 1980
        assert!(UtcTime::from_unix(1_792_195_199).zip_datetime().is_some());
    }
}
