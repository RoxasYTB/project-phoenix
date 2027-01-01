use chrono::{Local, TimeZone};
use gpui::SharedString;

pub fn fixed_now() -> Option<i64> {
    std::env::var("PHX_FIXED_NOW").ok()?.parse().ok()
}

pub fn format_time_full(ts: i64) -> SharedString {
    let Some(dt) = Local.timestamp_opt(ts, 0).single() else { return "".into() };
    let now = fixed_now().and_then(|t| Local.timestamp_opt(t, 0).single()).unwrap_or_else(Local::now);
    crate::calendar(dt, now)
}

pub fn recent(ts: i64) -> SharedString {
    use chrono::Datelike;
    let Some(dt) = Local.timestamp_opt(ts, 0).single() else { return "".into() };
    let now = fixed_now().and_then(|t| Local.timestamp_opt(t, 0).single()).unwrap_or_else(Local::now);
    match (now.date_naive() - dt.date_naive()).num_days() {
        0 => crate::clock(dt).into(),
        1 => crate::t!("time.yesterday_at", time = crate::clock(dt)),
        2..=6 => crate::intl::weekday_name(crate::locale(), dt.weekday().num_days_from_monday()).to_string().into(),
        _ => crate::short_date(dt).into(),
    }
}

pub fn format_time_short(ts: i64) -> SharedString {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|d| crate::clock(d).into())
        .unwrap_or_default()
}

pub fn muted_until(end_ms: i64) -> Option<SharedString> {
    let dt = Local.timestamp_millis_opt(end_ms).single()?;
    Some(crate::t!("thread.muted_until", time = mute_end_time(crate::locale(), dt.naive_local())))
}

fn mute_end_time(code: &str, t: chrono::NaiveDateTime) -> String {
    let pattern = match code {
        "en-US" => "%-m/%-d, %-I:%M %p",
        "en-GB" => "%d/%m, %H:%M",
        _ => "%d/%m %H:%M",
    };
    t.format(pattern).to_string()
}

pub fn format_day(ts: i64) -> SharedString {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|d| crate::long_date(d.date_naive()).into())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mute_end_follows_the_client_locale() {
        let t = chrono::NaiveDate::from_ymd_opt(2026, 11, 5).unwrap().and_hms_opt(15, 4, 0).unwrap();
        assert_eq!(mute_end_time("en-US", t), "11/5, 3:04 PM");
        assert_eq!(mute_end_time("en-GB", t), "05/11, 15:04");
        assert_eq!(mute_end_time("fr", t), "05/11 15:04");
    }
}
