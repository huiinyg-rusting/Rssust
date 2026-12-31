//! 从本机浏览器导出 Cookie，并合并保存到程序目录下的 `cookies.json`。

use cookie_scoop::{BrowserName, CookieSameSite, GetCookiesOptions, get_cookies};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::PathBuf;

/// 读取已有 Cookie JSON；文件缺失、为空或无法解析时返回空列表。
fn read_existing_cookies(path: &PathBuf) -> Vec<serde_json::Value> {
    if !path.exists() {
        return Vec::new();
    }
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return Vec::new(),
    };
    if text.trim().is_empty() {
        return Vec::new();
    }
    serde_json::from_str(&text).unwrap_or_default()
}

/// 编译期从 `src/router/*.rs` 注入的 cookie origin 列表（逗号分隔），独立二进制也可用。
/// 仅包含路由源码中 `// rssust-cookie-origin: https://...` 显式标记的域名。
fn embedded_cookie_origins() -> Vec<String> {
    option_env!("RSSUST_ROUTER_ORIGINS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// 自动推导 Cookie 导出域名（不抓取“所有上游”）：
/// 运行时实际请求过的 origin（本进程）→ 路由源码显式标记的 `rssust-cookie-origin` →
/// 已有 `cookies.json` 域名（刷新）→ 可选 `[cookie].origins` 补充。
fn auto_export_origins(existing: &[serde_json::Value]) -> Vec<String> {
    let mut origins = crate::easyuser::observed_origins();
    origins.extend(embedded_cookie_origins());
    for c in existing {
        if let Some(domain) = c.get("domain").and_then(|v| v.as_str())
            && !domain.is_empty()
        {
            origins.push(format!("https://{}", domain.trim_start_matches('.')));
        }
    }
    origins.extend(crate::config::cookie_origins());

    let mut seen = BTreeSet::new();
    origins
        .into_iter()
        .filter(|o| !o.is_empty() && seen.insert(o.clone()))
        .collect()
}

/// 从指定浏览器读取 Cookie，与程序目录中已有 Cookie 合并后写入 `cookies.json`。
///
/// 导出站点自动推导自运行时请求过的 origin、源码路由、已有 Cookie 域名，
/// 可选 `[cookie].origins` 作为额外补充。
pub async fn extract_cookies_to_json(target_browser: BrowserName) -> Result<(), io::Error> {
    let exe_path = std::env::current_exe().map_err(io::Error::other)?;
    let exe_dir = exe_path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "Could not get executable directory",
        )
    })?;
    let output_path = exe_dir.join("cookies.json");

    let existing = read_existing_cookies(&output_path);

    let origins = auto_export_origins(&existing);
    if origins.is_empty() {
        return Err(io::Error::other(
            "无法确定 Cookie 导出域名：请先通过路由访问上游，或配置 [cookie].origins",
        ));
    }
    let url = origins[0].clone();

    let result = get_cookies(
        GetCookiesOptions::new(url)
            .browsers(vec![target_browser])
            .origins(origins),
    )
    .await;

    for w in &result.warnings {
        eprintln!("warning: {w}");
    }

    if result.cookies.is_empty() && !result.warnings.is_empty() {
        return Err(io::Error::other(format!(
            "Failed to find cookies: {}",
            result.warnings.join("; ")
        )));
    }

    let filter = crate::easyuser::CookieFilter::from_config();
    let mut merged = existing;
    for cookie in result.cookies {
        let json_cookie = serde_json::json!({
            "name": cookie.name,
            "value": cookie.value,
            "domain": cookie.domain.unwrap_or_default(),
            "path": cookie.path.unwrap_or_default(),
            "secure": cookie.secure.unwrap_or(false),
            "httpOnly": cookie.http_only.unwrap_or(false),
            "sameSite": match cookie.same_site {
                Some(CookieSameSite::Strict) => "Strict",
                Some(CookieSameSite::Lax) => "Lax",
                Some(CookieSameSite::None) => "None",
                _ => "Unspecified",
            },
            "expirationDate": cookie.expires,
        });

        // 导出时也应用 [cookie] 的 include / exclude / ignore_expired 筛选
        if !filter.accepts(&json_cookie) {
            continue;
        }

        let replace_idx = merged.iter().position(|c| {
            c.get("name").and_then(|v| v.as_str())
                == Some(json_cookie["name"].as_str().unwrap_or_default())
                && c.get("domain").and_then(|v| v.as_str())
                    == Some(json_cookie["domain"].as_str().unwrap_or_default())
                && c.get("path").and_then(|v| v.as_str())
                    == Some(json_cookie["path"].as_str().unwrap_or_default())
        });

        match replace_idx {
            Some(idx) => merged[idx] = json_cookie,
            None => merged.push(json_cookie),
        }
    }

    let merged: Vec<_> = merged.into_iter().filter(|c| filter.accepts(c)).collect();
    let final_json = serde_json::to_string_pretty(&merged).map_err(io::Error::other)?;

    fs::write(&output_path, final_json)?;
    println!("Download cookies from {:?} done", target_browser);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::embedded_cookie_origins;

    #[test]
    fn embedded_cookie_origins_are_parseable() {
        // 编译期注入可能为空（无 build.rs env 时），但解析逻辑必须安全且去空。
        let origins = embedded_cookie_origins();
        assert!(origins.iter().all(|o| {
            (o.starts_with("https://") || o.starts_with("http://")) && o.contains('.')
        }));
    }
}
