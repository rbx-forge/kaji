//! UTC timestamps, without a date crate: the two formats needed here are
//! fixed and the arithmetic is a few lines.

use std::time::{SystemTime, UNIX_EPOCH};

/// A moment, in whole seconds since the Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utc(pub u64);

impl Utc {
    pub fn now() -> Self {
        Self(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        )
    }

    fn parts(self) -> (i64, u32, u32, u64, u64, u64) {
        let days = (self.0 / 86_400) as i64;
        let rest = self.0 % 86_400;
        let (y, m, d) = civil_from_days(days);
        (y, m, d, rest / 3600, rest % 3600 / 60, rest % 60)
    }

    /// `2026-12-09T10:00:00Z`, as Studio stamps a beta's `date`.
    pub fn iso(self) -> String {
        let (y, m, d, h, min, s) = self.parts();
        format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}Z")
    }

    /// `20261209T100000Z`, for backup file names.
    pub fn stamp(self) -> String {
        let (y, m, d, h, min, s) = self.parts();
        format!("{y:04}{m:02}{d:02}T{h:02}{min:02}{s:02}Z")
    }
}

/// Days since 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's
/// `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_moments_format_as_expected() {
        assert_eq!(Utc(0).iso(), "1970-01-01T00:00:00Z");
        assert_eq!(Utc(951_782_400).iso(), "2000-02-29T00:00:00Z");
        assert_eq!(Utc(1_796_814_000).iso(), "2026-12-09T11:00:00Z");
        assert_eq!(Utc(1_796_814_000).stamp(), "20261209T110000Z");
    }
}
