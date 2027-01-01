pub fn parse_ymd(date: &str) -> Option<(i64, u32, u32)> {
    let mut parts = date.split('-');
    let y = parts.next()?.parse::<i64>().ok()?;
    let m = parts.next()?.parse::<u32>().ok()?;
    let d = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() || !valid_ymd(y, m, d) {
        return None;
    }
    Some((y, m, d))
}

pub fn valid_ymd(y: i64, m: u32, d: u32) -> bool {
    if !(1970..=2099).contains(&y) || !(1..=12).contains(&m) || d == 0 {
        return false;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let max = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    d <= max
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

/// ISO week parts: ISO week-year, week number, and month of the week's Thursday.
pub fn iso_week_parts(date: &str) -> Option<(i64, u32, u32)> {
    let (y, m, d) = parse_ymd(date)?;
    let days = days_from_civil(y, m, d);
    let weekday = (days + 3).rem_euclid(7); // Monday = 0
    let thursday = days + (3 - weekday);
    let (iso_year, thursday_month, _) = civil_from_days(thursday);
    let jan1 = days_from_civil(iso_year, 1, 1);
    let week = (thursday - jan1) / 7 + 1;
    Some((iso_year, week as u32, thursday_month))
}

/// ISO-8601 week key (Monday start), e.g. `2025-W01`.
pub fn iso_week(date: &str) -> Option<String> {
    let (iso_year, week, _) = iso_week_parts(date)?;
    Some(format!("{iso_year:04}-W{week:02}"))
}

/// Month-local week: `(year, month, week)` with days 1-7 = week 1, 8-14 = week 2, etc.
pub fn week_of_month_parts(date: &str) -> Option<(i64, u32, u32)> {
    let (year, month, day) = parse_ymd(date)?;
    Some((year, month, (day - 1) / 7 + 1))
}

/// Stable month-local week key, e.g. `2026-01-W05`.
pub fn week_of_month_key(date: &str) -> Option<String> {
    let (year, month, week) = week_of_month_parts(date)?;
    Some(format!("{year:04}-{month:02}-W{week:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_week_boundaries() {
        assert_eq!(iso_week("2021-01-01").as_deref(), Some("2020-W53"));
        assert_eq!(iso_week("2024-12-30").as_deref(), Some("2025-W01"));
        assert_eq!(iso_week("2023-01-01").as_deref(), Some("2022-W52"));
        assert_eq!(iso_week("2025-04-07").as_deref(), Some("2025-W15"));
    }

    #[test]
    fn week_of_month_resets_each_month() {
        assert_eq!(week_of_month_parts("2026-01-01"), Some((2026, 1, 1)));
        assert_eq!(week_of_month_parts("2026-01-07"), Some((2026, 1, 1)));
        assert_eq!(week_of_month_parts("2026-01-08"), Some((2026, 1, 2)));
        assert_eq!(week_of_month_parts("2026-01-28"), Some((2026, 1, 4)));
        assert_eq!(week_of_month_parts("2026-01-29"), Some((2026, 1, 5)));
        assert_eq!(week_of_month_parts("2026-02-01"), Some((2026, 2, 1)));
        assert_eq!(
            week_of_month_key("2026-01-31").as_deref(),
            Some("2026-01-W05")
        );
        assert_eq!(
            week_of_month_key("2026-02-01").as_deref(),
            Some("2026-02-W01")
        );
    }

    #[test]
    fn iso_week_parts_use_thursday_month() {
        assert_eq!(iso_week_parts("2025-12-29"), Some((2026, 1, 1)));
        assert_eq!(iso_week_parts("2026-01-04"), Some((2026, 1, 1)));
        assert_eq!(iso_week_parts("2021-01-01"), Some((2020, 53, 12)));
        assert_eq!(iso_week_parts("2024-12-30"), Some((2025, 1, 1)));
        assert_eq!(iso_week_parts("2025-04-07"), Some((2025, 15, 4)));
    }
}
