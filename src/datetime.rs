//! Pure date/time helpers for `unixtimetostr` and `strtounixtime`.
//!
//! PIRCH was written in Delphi, so `unixtimetostr` follows Delphi's FormatDateTime.
//! ASSUMPTIONS: US-English Windows defaults (ShortDateFormat `m/d/yy`, LongDateFormat
//! `dddd, mmmm dd, yyyy`, ShortTimeFormat `h:mm AMPM`, LongTimeFormat `h:mm:ss AMPM`,
//! separators `/` and `:`); two-digit years below 50 are 20xx, others 19xx; text that
//! `strtounixtime` cannot read gives 0.

const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const SHORT_DATE: &str = "m/d/yy";
const LONG_DATE: &str = "dddd, mmmm dd, yyyy";
const SHORT_TIME: &str = "h:mm AMPM";
const LONG_TIME: &str = "h:mm:ss AMPM";

/// Broken-down local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Civil {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// 0 = Sunday.
    pub weekday: u32,
}

/// Days since 1970-01-01 to (year, month, day). (Howard Hinnant's algorithm.)
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Unix time plus the local UTC offset (seconds) to local civil time.
pub fn civil(unix: i64, utc_offset: i64) -> Civil {
    let t = unix + utc_offset;
    let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    let (year, month, day) = civil_from_days(days);
    Civil {
        year,
        month,
        day,
        hour: (secs / 3600) as u32,
        minute: (secs / 60 % 60) as u32,
        second: (secs % 60) as u32,
        weekday: (days + 4).rem_euclid(7) as u32,
    }
}

/// Local civil date and time to Unix time.
pub fn unix_from_civil(
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    utc_offset: i64,
) -> i64 {
    days_from_civil(year, month, day) * 86_400 + i64::from(hour * 3600 + minute * 60 + second)
        - utc_offset
}

/// Delphi FormatDateTime for local time `c`. Specifiers are case-insensitive; an empty format
/// acts as `c`.
pub fn format(fmt: &str, c: &Civil) -> String {
    let fmt = if fmt.is_empty() { "c" } else { fmt };
    let mut out = String::new();
    append(&mut out, &fmt.chars().collect::<Vec<_>>(), c);
    out
}

/// The am/pm specifier at `p` and its length: "am/pm" (5), "a/p" (3) or "ampm" (4).
fn ampm_at(p: &[char]) -> Option<usize> {
    let lower: String = p.iter().take(5).collect::<String>().to_ascii_lowercase();
    ["am/pm", "a/p", "ampm"]
        .iter()
        .find(|s| lower.starts_with(*s))
        .map(|s| s.len())
}

/// Whether an am/pm specifier follows (before the next `h`), making `h` 12-hour.
fn twelve_hour(rest: &[char]) -> bool {
    let mut quote = None;
    for i in 0..rest.len() {
        match (quote, rest[i]) {
            (Some(q), ch) if ch == q => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(rest[i]),
            (None, 'h' | 'H') => return false,
            (None, _) if ampm_at(&rest[i..]).is_some() => return true,
            _ => {}
        }
    }
    false
}

fn append(out: &mut String, f: &[char], c: &Civil) {
    let (mut i, mut last) = (0, ' ');
    while i < f.len() {
        let start = f[i];
        let mut token = start.to_ascii_uppercase();
        if token.is_ascii_uppercase() {
            if token == 'M' && last == 'H' {
                token = 'N';
            }
            last = token;
        }
        let count = f[i..]
            .iter()
            .take_while(|ch| ch.eq_ignore_ascii_case(&start))
            .count();
        let pad = |n: u32, width: usize| format!("{n:0width$}");
        let width = if count >= 2 { 2 } else { 1 };
        i += match token {
            'Y' => {
                out.push_str(&if count <= 2 {
                    pad(c.year.rem_euclid(100) as u32, 2)
                } else {
                    format!("{:04}", c.year)
                });
                count
            }
            'M' => {
                out.push_str(&match count {
                    1 | 2 => pad(c.month, count),
                    3 => MONTHS[c.month as usize - 1][..3].to_string(),
                    _ => MONTHS[c.month as usize - 1].to_string(),
                });
                count.min(4)
            }
            'D' => {
                match count {
                    1 | 2 => out.push_str(&pad(c.day, count)),
                    3 => out.push_str(&DAYS[c.weekday as usize][..3]),
                    4 => out.push_str(DAYS[c.weekday as usize]),
                    5 => append(out, &SHORT_DATE.chars().collect::<Vec<_>>(), c),
                    _ => append(out, &LONG_DATE.chars().collect::<Vec<_>>(), c),
                }
                count.min(6)
            }
            'H' => {
                let h = if twelve_hour(&f[i + width..]) {
                    (c.hour + 11) % 12 + 1
                } else {
                    c.hour
                };
                out.push_str(&pad(h, width));
                width
            }
            'N' => {
                out.push_str(&pad(c.minute, width));
                width
            }
            'S' => {
                out.push_str(&pad(c.second, width));
                width
            }
            'Z' => {
                out.push_str(if count >= 3 { "000" } else { "0" });
                if count >= 3 { 3 } else { 1 }
            }
            'T' => {
                append(
                    out,
                    &(if count >= 2 { LONG_TIME } else { SHORT_TIME })
                        .chars()
                        .collect::<Vec<_>>(),
                    c,
                );
                width
            }
            'C' => {
                append(out, &SHORT_DATE.chars().collect::<Vec<_>>(), c);
                if (c.hour, c.minute, c.second) != (0, 0, 0) {
                    out.push(' ');
                    append(out, &LONG_TIME.chars().collect::<Vec<_>>(), c);
                }
                1
            }
            'A' => match ampm_at(&f[i..]) {
                Some(4) => {
                    out.push_str(if c.hour >= 12 { "PM" } else { "AM" });
                    4
                }
                Some(len) => {
                    // Copy the chosen half from the format itself, keeping its case.
                    let half = (len - 1) / 2;
                    let from = if c.hour >= 12 { i + half + 1 } else { i };
                    out.extend(&f[from..from + half]);
                    len
                }
                None => {
                    out.push(start);
                    1
                }
            },
            '\'' | '"' => {
                let end = f[i + 1..]
                    .iter()
                    .position(|&ch| ch == start)
                    .map_or(f.len(), |p| i + 1 + p);
                out.extend(&f[i + 1..end]);
                end + 1 - i
            }
            _ => {
                out.push(start);
                1
            }
        };
    }
}

/// Reads `MM/DD/YY[YY] [HH:MM[:SS]] [AM|PM]` as local time; `None` if it doesn't fit.
pub fn parse(s: &str, utc_offset: i64) -> Option<i64> {
    let mut words = s.split_whitespace();
    let date: Vec<u32> = words
        .next()?
        .split('/')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    let [month, day, year] = date[..] else {
        return None;
    };
    let year = match year {
        0..=49 => 2000 + year,
        50..=99 => 1900 + year,
        _ => year,
    };
    let (mut time, mut meridian) = (vec![0, 0, 0], None);
    for word in words {
        match word.to_ascii_lowercase().as_str() {
            "am" => meridian = Some(false),
            "pm" => meridian = Some(true),
            w => {
                time = w
                    .split(':')
                    .map(|p| p.parse().ok())
                    .collect::<Option<_>>()?;
                time.resize(3, 0);
            }
        }
    }
    let hour = match meridian {
        Some(pm) if (1..=12).contains(&time[0]) => time[0] % 12 + if pm { 12 } else { 0 },
        Some(_) => return None,
        None => time[0],
    };
    let valid = (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && time[1] < 60
        && time[2] < 60;
    valid.then(|| {
        unix_from_civil(
            i64::from(year),
            month,
            day,
            hour,
            time[1],
            time[2],
            utc_offset,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // 1998-03-07 14:05:09 UTC, a Saturday.
    const T: i64 = 889_279_509;

    fn f(fmt: &str) -> String {
        format(fmt, &civil(T, 0))
    }

    #[test]
    fn civil_dates_round_trip() {
        let c = civil(T, 0);
        assert_eq!(
            (
                c.year, c.month, c.day, c.hour, c.minute, c.second, c.weekday
            ),
            (1998, 3, 7, 14, 5, 9, 6)
        );
        assert_eq!(civil(0, 0).weekday, 4); // 1970-01-01 was a Thursday
        assert_eq!(unix_from_civil(1998, 3, 7, 14, 5, 9, 0), T);
        assert_eq!(civil(T, -5 * 3600).hour, 9);
    }

    #[test]
    fn numeric_fields() {
        assert_eq!(f("yyyy/mm/dd"), "1998/03/07");
        assert_eq!(f("d m yy"), "7 3 98");
        assert_eq!(f("hh:nn:ss"), "14:05:09");
        assert_eq!(f("h:n:s"), "14:5:9");
    }

    #[test]
    fn m_after_h_means_minutes() {
        assert_eq!(f("hh:mm"), "14:05");
        assert_eq!(f("dd:mm:yy"), "07:03:98");
    }

    #[test]
    fn names_and_formats_scripts_use() {
        assert_eq!(f("ddd-mmm-yyy"), "Sat-Mar-1998");
        assert_eq!(f("dddd-mmmm-yyyy"), "Saturday-March-1998");
        assert_eq!(
            f("dddd, d mmmm yyy  hh:nn:ss"),
            "Saturday, 7 March 1998  14:05:09"
        );
        assert_eq!(f("DDDD"), "Saturday");
    }

    #[test]
    fn standard_formats_use_us_defaults() {
        assert_eq!(f("t"), "2:05 PM");
        assert_eq!(f("tt"), "2:05:09 PM");
        assert_eq!(f("ddddd"), "3/7/98");
        assert_eq!(f("dddddd"), "Saturday, March 07, 1998");
        assert_eq!(f("c"), "3/7/98 2:05:09 PM");
        assert_eq!(f(""), "3/7/98 2:05:09 PM");
        assert_eq!(format("c", &civil(86_400, 0)), "1/2/70");
    }

    #[test]
    fn twelve_hour_clock_and_quotes() {
        assert_eq!(f("h:nn am/pm"), "2:05 pm");
        assert_eq!(f("hh AM/PM"), "02 PM");
        assert_eq!(f("h a/p"), "2 p");
        assert_eq!(format("h am/pm", &civil(0, 0)), "12 am");
        assert_eq!(f("'Today is' dddd"), "Today is Saturday");
        assert_eq!(f("\"h\" h"), "h 14");
    }

    #[test]
    fn parsing_the_reference_format() {
        assert_eq!(
            parse("12/25/96 12:00 PM", 0),
            Some(unix_from_civil(1996, 12, 25, 12, 0, 0, 0))
        );
        assert_eq!(parse("01/01/2000 12:00 AM", 0), Some(946_684_800));
        assert_eq!(parse("3/7/98 14:05:09", 0), Some(T));
        assert_eq!(parse("3/7/98 2:05:09 pm", 0), Some(T));
        assert_eq!(
            parse("3/7/98", 0),
            Some(unix_from_civil(1998, 3, 7, 0, 0, 0, 0))
        );
        assert_eq!(parse("3/7/98 14:05:09", 3600), Some(T - 3600));
        assert_eq!(parse("garbage", 0), None);
        assert_eq!(parse("13/1/98", 0), None);
        assert_eq!(parse("", 0), None);
    }
}
