use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

const SECONDS_PER_DAY: i64 = 86_400;
const SECONDS_PER_HOUR: i64 = 3_600;
const SECONDS_PER_MINUTE: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub millisecond: u16,
}

impl DateTime {
    pub fn now() -> Self {
        platform::now_local()
    }
    
    pub fn now_utc() -> Self {
        let duration = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();

        Self::from_unix_timestamp(duration.as_secs() as i64, duration.subsec_millis() as u16)
    }

    pub fn from_unix_timestamp(total_seconds: i64, millisecond: u16) -> Self {
        let days_since_epoch = total_seconds.div_euclid(SECONDS_PER_DAY);
        let seconds_of_day = total_seconds.rem_euclid(SECONDS_PER_DAY);

        let (year, month, day) = civil_from_days(days_since_epoch);
        let hour = (seconds_of_day / SECONDS_PER_HOUR) as u8;
        let minute = ((seconds_of_day % SECONDS_PER_HOUR) / SECONDS_PER_MINUTE) as u8;
        let second = (seconds_of_day % SECONDS_PER_MINUTE) as u8;

        Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
            millisecond,
        }
    }

    pub fn to_iso8601_utc(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
            self.year, self.month, self.day, self.hour, self.minute, self.second, self.millisecond
        )
    }

    pub fn format(&self, pattern: &str) -> String {
        let mut output = String::with_capacity(pattern.len() + 16);
        let mut chars = pattern.chars();

        while let Some(ch) = chars.next() {
            if ch != '%' {
                output.push(ch);
                continue;
            }

            match chars.next() {
                Some('Y') => output.push_str(&format!("{:04}", self.year)),
                Some('m') => output.push_str(&format!("{:02}", self.month)),
                Some('d') |
                Some('D') => output.push_str(&format!("{:02}", self.day)),
                Some('H') => output.push_str(&format!("{:02}", self.hour)),
                Some('M') => output.push_str(&format!("{:02}", self.minute)),
                Some('S') => output.push_str(&format!("{:02}", self.second)),
                Some('%') => output.push('%'),
                Some(other) => {
                    output.push('%');
                    output.push(other);
                }
                None => output.push('%'),
            }
        }

        output
    }

    pub fn ticks(&self) -> i64 {
        const TICKS_PER_MILLISECOND: i64 = 10_000;
        const TICKS_PER_SECOND: i64 = 10_000_000;
        const TICKS_PER_MINUTE: i64 = 600_000_000;
        const TICKS_PER_HOUR: i64 = 36_000_000_000;
        const TICKS_PER_DAY: i64 = 864_000_000_000;

        let days = Self::days_since_year_1(
            self.year,
            self.month,
            self.day,
        );

        days * TICKS_PER_DAY
            + self.hour as i64 * TICKS_PER_HOUR
            + self.minute as i64 * TICKS_PER_MINUTE
            + self.second as i64 * TICKS_PER_SECOND
            + self.millisecond as i64 * TICKS_PER_MILLISECOND
    }

    fn days_since_year_1(year: i32, month: u8, day: u8) -> i64 {
        let y = year as i64 - 1;

        let days_before_year =
            365 * y + y / 4 - y / 100 + y / 400;

        let days_before_month = [
            0, 31, 59, 90, 120, 151,
            181, 212, 243, 273, 304, 334,
        ];

        let mut days = days_before_year
            + days_before_month[(month - 1) as usize] as i64
            + day as i64 - 1;

        // Leap year adjustment.
        if month > 2 && (
            year % 400 == 0 ||
            (year % 4 == 0 && year % 100 != 0)
        ) {
            days += 1;
        }

        days
    }
}

impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} UTC",
            self.year, self.month, self.day, self.hour, self.minute, self.second, self.millisecond
        )
    }
}

#[cfg(windows)]
mod platform {
    use super::DateTime;

    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    extern "system" {
        fn GetLocalTime(local_time: *mut SystemTime);
    }

    pub fn now_local() -> DateTime {
        let mut value = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };

        unsafe {
            GetLocalTime(&mut value as *mut SystemTime);
        }

        DateTime {
            year: value.year as i32,
            month: value.month as u8,
            day: value.day as u8,
            hour: value.hour as u8,
            minute: value.minute as u8,
            second: value.second as u8,
            millisecond: value.milliseconds,
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::DateTime;

    pub fn now_local() -> DateTime {
        DateTime::now_utc()
    }
}

pub fn current_datetime_utc() -> String {
    DateTime::now_utc().to_string()
}

fn civil_from_days(days_since_epoch: i64) -> (i32, u8, u8) {
    // Converts a day count relative to 1970-01-01 into a civil date in UTC.
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year = year + if month <= 2 { 1 } else { 0 };

    (year as i32, month as u8, day as u8)
}
