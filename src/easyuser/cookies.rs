use anyhow::{Result, anyhow};
use serde_json::Value;
use std::{env, fs};

/// 从可执行文件同目录的 `cookies.json` 读取 Cookie 请求头。
///
/// 可选的域名过滤器仅保留域名中包含该字符串的 Cookie；没有匹配项时返回 `None`。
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
