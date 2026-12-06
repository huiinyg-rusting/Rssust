use anyhow::{Error, anyhow};
use std::sync::OnceLock;
use tracing::{debug, warn};

/// 路由请求中使用的默认 Chrome User-Agent。
pub const UA_CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

/// 返回进程内共享的默认 Reqwest 客户端。
fn client() -> Result<&'static reqwest::Client, Error> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(60))
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(|error| anyhow!("failed to build reqwest client: {error}"))
}

/// 创建启用 Cookie 存储的 Reqwest 客户端。
pub fn client_with_cookie() -> Result<reqwest::Client, Error> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .cookie_store(true)
        .build()
        .map_err(|e| anyhow!("failed to build cookie client: {}", e))
}
/// 发送 GET 请求并返回响应正文文本。
///
/// 若当前任务处于缓存作用域，则会读取或写入对应的上游响应缓存。
pub async fn fetch_reqwest_get(url: &str) -> Result<String, Error> {
    debug!("GET {}", url);
    let result = async {
        if let Some(ttl) = crate::rate_limit::current_ttl() {
            let key = crate::rate_limit::make_key("GET", url, &[]);
            if let Some(cached) = crate::rate_limit::get_cached(&key, ttl) {
                debug!("GET cache hit: {}", url);
                return Ok(cached);
            }
            let body = client()?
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
            Ok(client()?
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

/// 发送带可选请求头和正文的 POST 请求，并返回响应正文文本。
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
        client()?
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

/// 发送 JSON POST 请求并返回响应正文文本。
pub async fn fetch_reqwest_post_json(url: &str, json_body: &str) -> Result<String, Error> {
    debug!("POST {} (json)", url);
    let result = async {
        client()?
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

/// 发送带自定义请求头的 JSON POST 请求，并在缓存作用域中缓存响应。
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
            let mut req = client()?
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
            let mut req = client()?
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

/// 发送带自定义请求头的 GET 请求，并在缓存作用域中缓存响应。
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
            let mut req = client()?.get(url);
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
            let mut req = client()?.get(url);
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

/// 发送带自定义请求头的 GET 请求；首次失败后等待两秒并重试一次。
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
/// 使用默认 `chrome124` 浏览器配置发送带 TLS 指纹伪装的 GET 请求。
///
/// 通过 `curl-impersonate-cli` 获取并运行对应二进制；其他浏览器配置见
/// [`fetch_browser_get_with_profile`]。
pub async fn fetch_browser_get(url: &str) -> Result<String, Error> {
    fetch_browser_get_with_profile(url, "chrome124").await
}

/// 使用指定浏览器配置发送带 TLS 指纹伪装的 GET 请求。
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

/// 使用默认浏览器配置发送带自定义请求头的 GET 请求。
pub async fn fetch_browser_get_with_headers(
    url: &str,
    headers: &[(&str, &str)],
) -> Result<String, Error> {
    fetch_browser_get_with_headers_profile(url, headers, "chrome124").await
}

/// 使用指定浏览器配置发送带自定义请求头的 GET 请求。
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
