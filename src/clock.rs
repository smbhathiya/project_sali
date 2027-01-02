//! Local dates and times. A moment is the number of minutes since 1970 on the clock on the
//! wall, so "every day at 9:00" stays at 9:00 when summer time starts.

use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

pub const HOUR: i64 = 60;
pub const DAY: i64 = 24 * HOUR;

fn local() -> SYSTEMTIME {
    // SAFETY: the struct is plain numbers, and Windows fills in the one we own.
    unsafe {
        let mut t: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    }
}

pub fn now() -> i64 {
    let t = local();
    let day = day_number(t.wYear.into(), t.wMonth.into(), t.wDay.into());
    day * DAY + i64::from(t.wHour) * HOUR + i64::from(t.wMinute)
}

/// The day in a text such as "2027-01-31 09:05".
pub fn day_of(when: &str) -> Option<i64> {
    let mut parts = when.get(..10)?.split('-').map(|p| p.parse().ok());
    Some(day_number(parts.next()??, parts.next()??, parts.next()??))
}

/// From 23:00 to 6:00.
pub fn is_late(now: i64) -> bool {
    !(6 * HOUR..23 * HOUR).contains(&now.rem_euclid(DAY))
}

/// The moment in a text such as "2027-01-31 09:05".
pub fn moment(when: &str) -> Option<i64> {
    let (_, time) = when.trim().split_once([' ', 'T'])?;
    let mut parts = time.split(':').map(|p| p.parse::<i64>().ok());
    let (hour, minute) = (parts.next()??, parts.next()??);
    let day = day_of(when.trim())?;
    let real = day_number_is_real(when.trim());
    (real && (0..24).contains(&hour) && (0..60).contains(&minute))
        .then_some(day * DAY + hour * HOUR + minute)
}

/// False for a day such as 31 February.
fn day_number_is_real(when: &str) -> bool {
    let Some(day) = day_of(when) else {
        return false;
    };
    let (y, m, d) = date(day);
    when.get(..10) == Some(&format!("{y:04}-{m:02}-{d:02}"))
}

/// The local date and time, such as "2027-01-31 09:05".
pub fn local_time() -> String {
    let t = local();
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute
    )
}

/// Days since 1970-01-01. Years are counted from March, which puts the leap day last.
fn day_number(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let y = year.rem_euclid(400);
    let days = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + y * 365 + y / 4 - y / 100 + days - 719_468
}

/// Year, month and day of a day number.
fn date(day: i64) -> (i64, usize, i64) {
    let day = day + 719_468;
    let era = day.div_euclid(146_097);
    let d = day.rem_euclid(146_097);
    let y = (d - d / 1460 + d / 36_524 - d / 146_096) / 365;
    let d = d - (365 * y + y / 4 - y / 100);
    let m = (5 * d + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let year = era * 400 + y + i64::from(month <= 2);
    (year, month as usize, d - (153 * m + 2) / 5 + 1)
}

/// "Today", "Tomorrow", "Yesterday" or "Fri 8 Jan", with the year when it isn't this one.
pub fn day_label(day: i64, today: i64) -> String {
    const WEEK: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    match day - today {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        -1 => "Yesterday".into(),
        _ => {
            let (year, month, d) = date(day);
            let week = WEEK[day.rem_euclid(7) as usize];
            let text = format!("{week} {d} {}", MONTHS[month - 1]);
            if year == date(today).0 {
                text
            } else {
                format!("{text} {year}")
            }
        }
    }
}

pub fn label(at: i64, now: i64) -> String {
    let time = at.rem_euclid(DAY);
    let day = day_label(at.div_euclid(DAY), now.div_euclid(DAY));
    format!("{day} {:02}:{:02}", time / HOUR, time % HOUR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_right() {
        assert_eq!(day_number(1970, 1, 1), 0);
        assert_eq!(day_of("1970-01-03 09:05"), Some(2));
        assert_eq!(day_of("soon"), None);
        assert_eq!(moment("1970-01-02 09:05"), Some(DAY + 9 * HOUR + 5));
        assert!(is_late(23 * HOUR) && is_late(DAY + 5 * HOUR) && !is_late(6 * HOUR));
        assert_eq!(moment("1970-01-02T09:05:00"), Some(DAY + 9 * HOUR + 5));
        for wrong in [
            "2027-02-31 09:00",
            "2027-01-01 24:00",
            "2027-01-01",
            "soon 09:00",
        ] {
            assert_eq!(moment(wrong), None, "{wrong}");
        }
        assert_eq!(day_number(2000, 3, 1), 11_017);
        for day in -200_000..200_000 {
            let (y, m, d) = date(day);
            assert_eq!(day_number(y, m as i64, d), day);
        }
        assert_eq!(date(day_number(2028, 2, 29)), (2028, 2, 29));
    }

    #[test]
    fn labels_read_well() {
        let now = day_number(2027, 1, 1) * DAY + 18 * HOUR;
        assert_eq!(label(now + 5, now), "Today 18:05");
        assert_eq!(label(now + 6 * HOUR, now), "Tomorrow 00:00");
        assert_eq!(label(now - 19 * HOUR, now), "Yesterday 23:00");
        assert_eq!(label(now + 7 * DAY, now), "Fri 8 Jan 18:00");
        assert_eq!(label(now + 365 * DAY, now), "Sat 1 Jan 2028 18:00");
        // Twice, in case the minute changes in between.
        let same = || local_time().ends_with(&label(super::now(), super::now())[6..]);
        assert!(same() || same());
    }
}
