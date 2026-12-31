use anyhow::{Result, anyhow};
use reqwest::Url;
use serde_json::Value;
use std::{env, fs, time::UNIX_EPOCH};

/// Cookie 筛选规则。
///
/// `include` / `exclude` 按大小写不敏感的子串匹配 Cookie 的 `name` 或 `domain`；
/// `url` 存在时按 RFC 6265 检查域名、路径与 `secure`。
#[derive(Clone, Debug, Default)]
pub struct CookieFilter {
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub ignore_expired: bool,
    pub url: Option<Url>,
}

impl CookieFilter {
    /// 从运行时配置 `[cookie]` 构建筛选规则。
    pub fn from_config() -> Self {
        Self {
            include: crate::config::cookie_include(),
            exclude: crate::config::cookie_exclude(),
            ignore_expired: crate::config::cookie_ignore_expired(),
            url: None,
        }
    }

    /// 按规则筛选 Cookie 列表并拼成 `Cookie` 请求头；无匹配项返回 `None`。
    pub fn select(&self, cookies: &[Value]) -> Option<String> {
        let mut pairs = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for cookie in cookies {
            let Some(name) = cookie.get("name").and_then(|v| v.as_str()) else {
                continue;
            };
            let Some(value) = cookie.get("value").and_then(|v| v.as_str()) else {
                continue;
            };
            if !self.accepts(cookie) || !seen.insert(name.to_string()) {
                continue;
            }
            pairs.push(format!("{}={}", name, value));
        }
        if pairs.is_empty() {
            None
        } else {
            Some(pairs.join("; "))
        }
    }

    /// 判断单条 Cookie 是否通过筛选规则。
    pub fn accepts(&self, cookie: &Value) -> bool {
        let name = cookie.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let domain = cookie.get("domain").and_then(|v| v.as_str()).unwrap_or("");
        let lower_name = name.to_lowercase();
        let lower_domain = domain.to_lowercase();

        if !self.include.is_empty()
            && !self.include.iter().any(|s| {
                lower_name.contains(&s.to_lowercase()) || lower_domain.contains(&s.to_lowercase())
            })
        {
            return false;
        }
        if self.exclude.iter().any(|s| {
            lower_name.contains(&s.to_lowercase()) || lower_domain.contains(&s.to_lowercase())
        }) {
            return false;
        }

        if self.ignore_expired
            && let Some(exp) = cookie.get("expirationDate").and_then(|v| v.as_f64())
            && exp > 0.0
        {
            let now = std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs_f64())
                .unwrap_or(0.0);
            if now >= exp {
                return false;
            }
        }
        if let Some(url) = &self.url {
            if cookie
                .get("secure")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
                && url.scheme() != "https"
            {
                return false;
            }
            if !domain_matches(domain, url.host_str().unwrap_or("")) {
                return false;
            }
            let path = cookie.get("path").and_then(|v| v.as_str()).unwrap_or("/");
            if !path_matches(path, url.path()) {
                return false;
            }
        }
        true
    }
}

/// 匹配 Cookie 的域名与目标主机：带前导点允许子域，否则要求精确匹配。
fn domain_matches(cookie_domain: &str, host: &str) -> bool {
    let cookie_domain = cookie_domain.trim().to_lowercase();
    let host = host.trim_end_matches('.').to_lowercase();
    if cookie_domain.is_empty() || host.is_empty() {
        return false;
    }
    if let Some(base) = cookie_domain.strip_prefix('.') {
        host == base || host.ends_with(&format!(".{}", base))
    } else {
        host == cookie_domain
    }
}

/// RFC 6265 路径匹配。
fn path_matches(cookie_path: &str, url_path: &str) -> bool {
    let cookie_path = if cookie_path.is_empty() {
        "/"
    } else {
        cookie_path
    };
    if !url_path.starts_with(cookie_path) {
        return false;
    }
    cookie_path.ends_with('/')
        || url_path.len() == cookie_path.len()
        || url_path.as_bytes()[cookie_path.len()] == b'/'
}

/// 读取可执行文件同目录的 `cookies.json`。
fn read_cookies() -> Result<Vec<Value>> {
    let exe_path = env::current_exe()?;
    let exe_dir = exe_path
        .parent()
        .ok_or_else(|| anyhow!("Could not get executable directory"))?;
    let content = fs::read_to_string(exe_dir.join("cookies.json"))
        .map_err(|_| anyhow!("无法读取 cookies.json"))?;
    let cookies: Value = serde_json::from_str(content.as_str())?;
    cookies
        .as_array()
        .cloned()
        .ok_or_else(|| anyhow!("cookies.json 格式错误, 预期数组"))
}

/// 按目标 URL 的协议、主机和路径筛选 Cookie，并生成 `Cookie` 请求头。
///
/// 同时应用 `[cookie]` 的 `include` / `exclude` / `ignore_expired` 规则。
pub fn load_cookie_header_for_url(url: &str) -> Result<Option<String>> {
    let mut filter = CookieFilter::from_config();
    filter.url = Some(Url::parse(url)?);
    Ok(filter.select(&read_cookies()?))
}

/// 供需要登录态的路由显式调用：按目标 URL 取 Cookie 头，失败或未匹配时返回 `None`。
pub fn cookie_header_for_url(url: &str) -> Option<String> {
    match load_cookie_header_for_url(url) {
        Ok(header) => header,
        Err(e) => {
            tracing::warn!("load cookie for {} failed: {}", url, e);
            None
        }
    }
}
