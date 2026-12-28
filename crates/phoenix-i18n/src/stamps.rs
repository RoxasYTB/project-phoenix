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
    let time = if crate::locale() == "en" { dt.format("%-m/%-d, %-I:%M %p") } else { dt.format("%d/%m %H:%M") };
    Some(crate::t!("thread.muted_until", time = time.to_string()))
}

pub fn format_day(ts: i64) -> SharedString {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|d| crate::long_date(d.date_naive()).into())
        .unwrap_or_default()
}
