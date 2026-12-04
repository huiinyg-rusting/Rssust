use anyhow::{Error, Result, anyhow};
use chrono::{DateTime, TimeZone};
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime};
use serde_json::Value;
use std::ffi::{CStr, CString, c_char};
use std::fs;
use std::result::Result::Ok;
use std::sync::OnceLock;
use std::{collections::HashMap, env};
use tracing::{debug, warn};

#[derive(Debug)]
pub struct HttpError {
    pub status: u16,
    pub message: String,
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HTTP {}: {}", self.status, self.message)
    }
}

impl std::error::Error for HttpError {}

impl HttpError {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        HttpError {
            status,
            message: message.into(),
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(400, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(404, message)
    }

    pub fn bad_gateway(message: impl Into<String>) -> Self {
        Self::new(502, message)
    }
}

/* 默认浏览器 UA 常量：很多上游站点会拦截空/默认 UA，路由构造请求头时用它 */
pub const UA_CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .expect("failed to build reqwest client")
    })
}

pub fn client_with_cookie() -> Result<reqwest::Client, Error> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .cookie_store(true)
        .build()
        .map_err(|e| anyhow!("failed to build cookie client: {}", e))
}

pub fn params_to_hashmap(query: &str) -> HashMap<String, String> {
    let mut params = HashMap::new();

    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=') {
            let value = urlencoding::decode(value)
                .map(|c| c.into_owned())
                .unwrap_or_else(|_| value.to_string());
            params.insert(key.to_string(), value);
        } else if !pair.is_empty() {
            // 处理没有等号的参数（如 "flag"），值设为空字符串
            params.insert(pair.to_string(), String::new());
        }
    }
    params
}

/* 参数读取助手系列：req_xxx 中的 req 指“请求参数（request param）”，不是“必需（require）”
用于从 ?a=b&c=d 解析出的 HashMap 里安全取值，避免每个路由手写 Option 处理 */
pub fn req_param(params: &HashMap<String, String>, key: &str, desc: &str) -> Result<String, Error> {
    params
        .get(key)
        .cloned()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Params should contain {} ({})", key, desc))
}

pub fn req_optional(params: &HashMap<String, String>, key: &str) -> Option<String> {
    params.get(key).cloned()
}

pub fn req_usize(params: &HashMap<String, String>, key: &str, desc: &str) -> Result<usize, Error> {
    let raw = req_param(params, key, desc)?;
    raw.parse::<usize>().map_err(|_| {
        anyhow!(
            "Param {} must be a positive integer ({}), got \"{}\"",
            key,
            desc,
            raw
        )
    })
}

pub fn opt_usize(params: &HashMap<String, String>, key: &str, default: usize) -> usize {
    params
        .get(key)
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(default)
}

pub fn hashmap_to_params(hashmap: HashMap<String, String>) -> String {
    let mut response: String = String::new();
    for (key, value) in hashmap.iter() {
        if !response.is_empty() {
            response.push('&');
        }
        response.push_str(key);
        response.push('=');
        response.push_str(value);
    }
    response
}

pub async fn fetch_reqwest_get(url: &str) -> Result<String, Error> {
    debug!("GET {}", url);
    let result = async {
        if let Some(ttl) = crate::rate_limit::current_ttl() {
            let key = crate::rate_limit::make_key("GET", url, &[]);
            if let Some(cached) = crate::rate_limit::get_cached(&key, ttl) {
                debug!("GET cache hit: {}", url);
                return Ok(cached);
            }
            let body = client()
                .get(url)
                .send()
                .await
                .map_err(Error::from)?
                .text()
                .await
                .map_err(Error::from)?;
            crate::rate_limit::store(&key, &body);
            Ok(body)
        } else {
            Ok(client()
                .get(url)
                .send()
                .await
                .map_err(Error::from)?
                .text()
                .await
                .map_err(Error::from)?)
        }
    }
    .await;
    if let Err(ref e) = result {
        warn!("GET {} failed: {}", url, e);
    }
    result
}

pub async fn fetch_reqwest_post(
    url: &str,
    body: String,
    header: Option<reqwest::header::HeaderMap>,
) -> Result<String, Error> {
    debug!("POST {}", url);
    let header_noop = if let Some(t) = header {
        t
    } else {
        reqwest::header::HeaderMap::new()
    };
    let result = async {
        client()
            .post(url)
            .headers(header_noop)
            .body(body)
            .send()
            .await
            .map_err(Error::from)?
            .text()
            .await
            .map_err(Error::from)
    }
    .await;
    if let Err(ref e) = result {
        warn!("POST {} failed: {}", url, e);
    }
    result
}

pub async fn fetch_reqwest_post_json(url: &str, json_body: &str) -> Result<String, Error> {
    debug!("POST {} (json)", url);
    let result = async {
        client()
            .post(url)
            .header("Content-Type", "application/json")
            .body(json_body.to_string())
            .send()
            .await
            .map_err(Error::from)?
            .text()
            .await
            .map_err(Error::from)
    }
    .await;
    if let Err(ref e) = result {
        warn!("POST {} failed: {}", url, e);
    }
    result
}

pub async fn fetch_reqwest_post_json_with_headers(
    url: &str,
    json_body: &str,
    headers: &[(&str, &str)],
) -> Result<String, Error> {
    debug!("POST {} (json, with headers)", url);
    let result = async {
        if let Some(ttl) = crate::rate_limit::current_ttl() {
            let key = crate::rate_limit::make_key("POST", url, headers);
            if let Some(cached) = crate::rate_limit::get_cached(&key, ttl) {
                debug!("POST cache hit: {}", url);
                return Ok(cached);
            }
            let mut req = client()
                .post(url)
                .header("Content-Type", "application/json")
                .body(json_body.to_string());
            for &(k, v) in headers {
                req = req.header(k, v);
            }
            let body = req
                .send()
                .await
                .map_err(Error::from)?
                .text()
                .await
                .map_err(Error::from)?;
            crate::rate_limit::store(&key, &body);
            Ok(body)
        } else {
            let mut req = client()
                .post(url)
                .header("Content-Type", "application/json")
                .body(json_body.to_string());
            for &(k, v) in headers {
                req = req.header(k, v);
            }
            Ok(req
                .send()
                .await
                .map_err(Error::from)?
                .text()
                .await
                .map_err(Error::from)?)
        }
    }
    .await;
    if let Err(ref e) = result {
        warn!("POST {} failed: {}", url, e);
    }
    result
}

pub async fn fetch_reqwest_get_with_headers(
    url: &str,
    headers: &[(&str, &str)],
) -> Result<String, Error> {
    debug!("GET {} (with headers)", url);
    let result = async {
        if let Some(ttl) = crate::rate_limit::current_ttl() {
            let key = crate::rate_limit::make_key("GET", url, headers);
            if let Some(cached) = crate::rate_limit::get_cached(&key, ttl) {
                debug!("GET cache hit: {}", url);
                return Ok(cached);
            }
            let mut req = client().get(url);
            for &(key, value) in headers {
                req = req.header(key, value);
            }
            let body = req
                .send()
                .await
                .map_err(Error::from)?
                .text()
                .await
                .map_err(Error::from)?;
            crate::rate_limit::store(&key, &body);
            Ok(body)
        } else {
            let mut req = client().get(url);
            for &(key, value) in headers {
                req = req.header(key, value);
            }
            Ok(req
                .send()
                .await
                .map_err(Error::from)?
                .text()
                .await
                .map_err(Error::from)?)
        }
    }
    .await;
    if let Err(ref e) = result {
        warn!("GET {} failed: {}", url, e);
    }
    result
}

/* 带 1 次重试的 GET：上游偶发限速或超时（如 Steam 对数据中心 IP 的抖动）时，
间隔 2 秒重试一次，两次都失败才返回错误 */
pub async fn fetch_reqwest_get_with_retry(
    url: &str,
    headers: &[(&str, &str)],
) -> Result<String, Error> {
    match fetch_reqwest_get_with_headers(url, headers).await {
        Ok(v) => Ok(v),
        Err(e) => {
            warn!("GET {} retrying once: {}", url, e);
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            fetch_reqwest_get_with_headers(url, headers).await
        }
    }
}

pub fn parse_bool(value: Option<&String>, default: bool) -> bool {
    match value.map(String::as_str) {
        Some("1") | Some("true") | Some("True") => true,
        Some("0") | Some("false") | Some("False") => false,
        Some(other) => other.parse().unwrap_or(default),
        None => default,
    }
}

pub fn load_cookie_header(domain_filter: Option<&str>) -> Result<Option<String>> {
    let exe_path = env::current_exe()?;
    let exe_dir = exe_path
        .parent()
        .ok_or_else(|| anyhow!("Could not get executable directory"))?;
    let cookie_path = exe_dir.join("cookies.json");
    let content = fs::read_to_string(cookie_path).map_err(|_| anyhow!("无法读取 cookies.json"))?;
    let cookies: Value = serde_json::from_str(content.as_str())?;
    let cookie_array = cookies
        .as_array()
        .ok_or_else(|| anyhow!("cookies.json 格式错误, 预期数组"))?;
    let cookie_pairs: Vec<String> = cookie_array
        .iter()
        .filter_map(|cookie| {
            if let Some(filter) = domain_filter {
                let domain = cookie.get("domain")?.as_str()?;
                if !domain.contains(filter) {
                    return None;
                }
            }
            let name = cookie.get("name")?.as_str()?;
            let value = cookie.get("value")?.as_str()?;
            Some(format!("{}={}", name, value))
        })
        .collect();
    if cookie_pairs.is_empty() {
        Ok(None)
    } else {
        Ok(Some(cookie_pairs.join("; ")))
    }
}

pub fn now() -> String {
    /* 当前时间的 RSS 标准格式（RFC 2822，含东八区偏移） */
    Local::now().format("%a, %d %b %Y %H:%M:%S %z").to_string()
}

/* 解析“x月y日”中文日期（年份取当前年），返回 RSS 标准时间 */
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
/* 去掉字符串两端双引号：serde_json 的 Value::to_string() 会给字符串加引号，常用此清理 */
pub fn no_double_quotes(s: String) -> String {
    s.trim_matches('"').to_string()
}

/* 剥离富文本里的 <script>/<style> 块：抓取的正文 HTML 常混入广告脚本，RSS 里应去掉 */
pub fn strip_script_style(html: &str) -> String {
    let re_script = regex::Regex::new(r"(?is)<script.*?</script>").unwrap();
    let re_style = regex::Regex::new(r"(?is)<style.*?</style>").unwrap();
    re_style
        .replace_all(&re_script.replace_all(html, ""), "")
        .into_owned()
}

/* 按名读环境变量（如 GITHUB_TOKEN），找不到返回 None */
pub fn env_search(s: &str) -> Option<String> {
    env::var(s).ok()
}

pub fn timestamp_to_rss(ts: i64) -> String {
    DateTime::from_timestamp(ts, 0)
        .map(|dt| dt.format("%a, %d %b %Y %H:%M:%S %z").to_string())
        .unwrap_or_else(now)
}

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

/// 带浏览器 TLS 指纹伪装的 GET 请求（绕过 Cloudflare 等反爬）
/// 使用 curl-impersonate-cli (curl-impersonate) 模拟浏览器指纹
/// 默认 chrome124；某些站点（如 openai.com）仅对特定旧指纹放行，可换用
/// `fetch_browser_get_with_profile` 指定其它 profile。
/// 需要启用 cargo feature "download" 自动下载预编译二进制
pub async fn fetch_browser_get(url: &str) -> Result<String, Error> {
    fetch_browser_get_with_profile(url, "chrome124").await
}

/// 带浏览器指纹伪装的 GET 请求（可指定 profile，如 chrome110 / edge99）
pub async fn fetch_browser_get_with_profile(url: &str, profile: &str) -> Result<String, Error> {
    debug!("GET (browser/{}) {}", profile, url);
    let opts = curl_impersonate_cli::download::DownloadOptions::default();
    let bin = curl_impersonate_cli::download::ensure_binary(profile, &opts)
        .await
        .map_err(|e| anyhow!("ensure binary failed: {}", e))?;
    let resp = curl_impersonate_cli::Request::get(bin, url)
        .follow_redirects(true)
        .timeout_secs(30.0)
        .send()
        .await
        .map_err(|e| anyhow!("browser get failed: {}", e))?;
    let text = resp.body;
    if text.is_empty() {
        warn!("GET (browser/{}) {} returned empty body", profile, url);
    }
    Ok(text)
}

/// 带浏览器指纹伪装的 GET 请求（支持自定义头）
pub async fn fetch_browser_get_with_headers(
    url: &str,
    headers: &[(&str, &str)],
) -> Result<String, Error> {
    fetch_browser_get_with_headers_profile(url, headers, "chrome124").await
}

/// 带浏览器指纹伪装的 GET 请求（支持自定义头 + 指定 profile）
pub async fn fetch_browser_get_with_headers_profile(
    url: &str,
    headers: &[(&str, &str)],
    profile: &str,
) -> Result<String, Error> {
    debug!("GET (browser/{}) {} (with headers)", profile, url);
    let opts = curl_impersonate_cli::download::DownloadOptions::default();
    let bin = curl_impersonate_cli::download::ensure_binary(profile, &opts)
        .await
        .map_err(|e| anyhow!("ensure binary failed: {}", e))?;
    let mut req = curl_impersonate_cli::Request::get(bin, url)
        .follow_redirects(true)
        .timeout_secs(30.0);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| anyhow!("browser get failed: {}", e))?;
    let text = resp.body;
    if text.is_empty() {
        warn!("GET (browser/{}) {} returned empty body", profile, url);
    }
    Ok(text)
}

pub fn truncate(s: &str, n: usize) -> String {
    let mut cs = s.chars();
    let mut out: String = cs.by_ref().take(n).collect();
    if cs.next().is_some() {
        out.push('…');
    }
    out
}

/// 过滤 XML 1.0 不允许的字符（如上游正文偶发的 \x05 / \x1E 控制字符），避免 RSS 变成非法 XML
pub fn sanitize_xml_text(s: &str) -> String {
    s.chars()
        .filter(|c| {
            matches!(c, '\t' | '\n' | '\r')
                || ('\u{20}'..='\u{D7FF}').contains(c)
                || ('\u{E000}'..='\u{FFFD}').contains(c)
                || ('\u{10000}'..='\u{10FFFF}').contains(c)
        })
        .collect()
}

pub fn resolve_url(href: &str, base: &str) -> String {
    if href.starts_with("http") {
        return href.to_string();
    }
    if let Some(i) = href.find(':') {
        let (before, _) = href.split_at(i);
        if !before.contains('/') {
            return href.to_string();
        }
    }
    let (scheme, rest) = base.split_once("://").unwrap_or(("http", base));
    let (host, path) = match rest.split_once('/') {
        Some((h, p)) => (h, p),
        None => (rest, ""),
    };
    let mut segs: Vec<&str> = if href.starts_with('/') {
        Vec::new()
    } else {
        path.split('/').filter(|s| !s.is_empty()).collect()
    };
    for part in href.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            segs.pop();
        } else {
            segs.push(part);
        }
    }
    format!("{}://{}/{}", scheme, host, segs.join("/"))
}

pub fn string_to_cstring(s: &str, allow_empty: bool) -> *mut c_char {
    if !allow_empty && s.is_empty() {
        return CString::new("Internal Server Error").unwrap().into_raw();
    }
    match CString::new(s) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

pub fn cstring_to_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let string = unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned();
    string
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_xml_text() {
        assert_eq!(
            sanitize_xml_text("2025-\u{5}2026年\tOK\n"),
            "2025-2026年\tOK\n"
        );
        assert_eq!(sanitize_xml_text("正常文本😀"), "正常文本😀");
    }

    #[test]
    fn test_cstring_round_trip() {
        let ptr = string_to_cstring("中文", true);
        assert!(!ptr.is_null());
        assert_eq!(cstring_to_string(ptr), "中文");
        unsafe { drop(CString::from_raw(ptr)) };
        assert_eq!(cstring_to_string(std::ptr::null_mut()), "");
    }
}
