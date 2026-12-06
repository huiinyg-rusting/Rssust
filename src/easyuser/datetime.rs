use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, TimeZone};

/// 返回当前本地时间的 RFC 2822 格式字符串，供 RSS `pubDate` 使用。
pub fn now() -> String {
    Local::now().format("%a, %d %b %Y %H:%M:%S %z").to_string()
}

/// 将“月日”形式的中文日期按当前年份解析为 RSS 日期字符串。
///
/// 日期格式不正确或超出有效日历范围时返回 `None`。
pub fn chinese_date_to_parse(input: &str) -> Option<String> {
    let re = regex::Regex::new(r"(\d{1,2})月(\d{1,2})日").ok()?;
    let caps = re.captures(input)?;
    let month = caps.get(1)?.as_str().parse::<u32>().ok()?;
    let day = caps.get(2)?.as_str().parse::<u32>().ok()?;
    let year = Local::now().year();
    Some(
        NaiveDate::from_ymd_opt(year, month, day)?
            .format("%a, %d %b %Y 00:00:00 +0800")
            .to_string(),
    )
}

/// 将 Unix 时间戳转换为 RSS 日期字符串；时间戳无效时使用当前时间。
pub fn timestamp_to_rss(ts: i64) -> String {
    DateTime::from_timestamp(ts, 0)
        .map(|dt| dt.format("%a, %d %b %Y %H:%M:%S %z").to_string())
        .unwrap_or_else(now)
}

/// 将 `YYYY-MM-DD HH:MM:SS` 日期时间按东八区解释并转换为 RSS 日期字符串。
///
/// 输入无法解析或日期无效时返回 `None`。
pub fn datetime_str_to_rss(datetime_str: &str) -> Option<String> {
    let naive = NaiveDateTime::parse_from_str(datetime_str, "%Y-%m-%d %H:%M:%S").ok()?;
    let fixed = chrono::FixedOffset::east_opt(8 * 3600)?;
    Some(
        fixed
            .from_local_datetime(&naive)
            .single()?
            .format("%a, %d %b %Y %H:%M:%S %z")
            .to_string(),
    )
}

/// 解析 RFC3339（ISO8601）时间字符串 → RSS pubDate，无效返回当前时间
pub fn rfc3339_to_rss(s: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.format("%a, %d %b %Y %H:%M:%S %z").to_string())
        .unwrap_or_else(now)
}

/// 解析 RFC3339 时间字符串并统一转为 UTC → RSS pubDate，无效返回当前时间
pub fn rfc3339_to_rss_utc(s: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| {
            dt.with_timezone(&chrono::Utc)
                .format("%a, %d %b %Y %H:%M:%S %z")
                .to_string()
        })
        .unwrap_or_else(now)
}

/// 解析 RFC2822 时间字符串 → RSS pubDate，无效返回当前时间
pub fn rfc2822_to_rss(s: &str) -> String {
    chrono::DateTime::parse_from_rfc2822(s)
        .map(|dt| dt.format("%a, %d %b %Y %H:%M:%S %z").to_string())
        .unwrap_or_else(|_| now())
}

/// 按指定格式解析日期字符串（无时间）→ RSS pubDate（固定 00:00:00 + 时区偏移）
pub fn date_str_to_rss(date_str: &str, fmt: &str, offset: &str) -> Option<String> {
    chrono::NaiveDate::parse_from_str(date_str, fmt)
        .ok()
        .map(|d| {
            d.format(&format!("%a, %d %b %Y 00:00:00 {}", offset))
                .to_string()
        })
}

/// "YYYY-MM-DD HH:MM:SS" 格式的字符串转 RSS pubDate（输入视为 UTC 时间，自动换算为东八区）
pub fn utc_str_to_rss(datetime_str: &str) -> Option<String> {
    let naive = NaiveDateTime::parse_from_str(datetime_str, "%Y-%m-%d %H:%M:%S").ok()?;
    let fixed = chrono::FixedOffset::east_opt(8 * 3600)?;
    let wall = fixed.from_utc_datetime(&naive).naive_local();
    datetime_str_to_rss(&wall.format("%Y-%m-%d %H:%M:%S").to_string())
}
