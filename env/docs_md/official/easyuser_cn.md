# 给用户使用的函数——简便

## 位置

`src/easyuser.rs` 兼容门面及 `src/easyuser/` 子模块。

实现按职责拆分为 `http`（上游请求）、`params`（参数）、`cookies`、`datetime`、
`content`（内容处理）、`ffi`（C 字符串）和 `error`。原有 `easyuser::函数名`
路径通过重导出保持兼容，路由仍可使用 `use crate::easyuser::*;`。

## 概述

封装了一系列辅助函数，供路由开发者（router）方便地调用。实现位于职责子模块中，
由 `easyuser.rs` 统一重导出；路由仍通过 `use crate::easyuser::*;` 导入，不需要修改调用路径。

---

## 爬虫类

> **异步**：项目已迁移到 `tokio` 异步运行时，以下 fetch 函数均为 `async fn`，调用时必须加 `.await`，例如 `fetch_reqwest_get(&url).await?`。`fetch_reqwest_*` 函数共享一个全局 `reqwest::Client`（`OnceLock` 懒加载）并复用连接池；`fetch_browser_get*` 则使用 `curl-impersonate-cli`。
>
> **缓存**：对在 `config.toml` 的 `routes.rate_limit` 中配置了间隔的路由，`fetch_reqwest_get()`、`fetch_reqwest_get_with_headers()` 和 `fetch_reqwest_post_json_with_headers()` 会在缓存间隔内复用上游响应。其他 POST helper 不会自动缓存。路由处理失败时，路由级缓存会清理。
>
> **浏览器指纹**：另有 `fetch_browser_get*` 系列（基于 curl-impersonate-cli）用于绕过 Cloudflare 等按 TLS 指纹反爬的站点，见下文。

### UA_CHROME

**签名**: `pub const UA_CHROME: &str`

预置的 Chrome 浏览器 User-Agent 字符串。需要自定义 UA 时配合 `fetch_reqwest_get_with_headers()` 使用：

```rust
fetch_reqwest_get_with_headers(&url, &[("User-Agent", UA_CHROME), ("Accept", "application/json")]).await?;
```

### fetch_reqwest_get()

**签名**: `pub async fn fetch_reqwest_get(url: &str) -> Result<String, Error>`

使用 `reqwest` 库发送 HTTP GET 请求，返回响应文本。不携带 Cookie，不执行 JavaScript。
上游返回 4xx/5xx 时仍返回其响应正文，不会仅因状态码而报错；是否符合预期需由调用路由判断。

### fetch_reqwest_get_with_headers()

**签名**: `pub async fn fetch_reqwest_get_with_headers(url: &str, headers: &[(&str, &str)]) -> Result<String, Error>`

使用 `reqwest` 库发送带自定义 Header 的 HTTP GET 请求。

示例：
```rust
let headers = &[("Referer", "https://example.com"), ("Cookie", "session=abc")];
fetch_reqwest_get_with_headers("https://api.example.com/data", headers).await?;
```

### fetch_reqwest_get_with_retry()

**签名**: `pub async fn fetch_reqwest_get_with_retry(url: &str, headers: &[(&str, &str)]) -> Result<String, Error>`

带 1 次重试的 GET 请求：失败时间隔 2 秒重试一次，两次都失败才返回错误。适用于偶发限速或抖动的上游（如 Steam 商店 API 对数据中心 IP 的间歇超时）。

示例：
```rust
fetch_reqwest_get_with_retry("https://api.example.com/data", &[("User-Agent", UA_CHROME)]).await?;
```

### fetch_reqwest_post()

**签名**: `pub async fn fetch_reqwest_post(url: &str, body: String, header: Option<reqwest::header::HeaderMap>) -> Result<String, Error>`

使用 `reqwest` 库发送 HTTP POST 请求，返回响应文本。第三个参数 `header` 用于自定义请求头，不需要时传 `None`。

### fetch_reqwest_post_json()

**签名**: `pub async fn fetch_reqwest_post_json(url: &str, json_body: &str) -> Result<String, Error>`

使用 `reqwest` 库发送 Content-Type 为 `application/json` 的 HTTP POST 请求。

### fetch_reqwest_post_json_with_headers()

**签名**: `pub async fn fetch_reqwest_post_json_with_headers(url: &str, json_body: &str, headers: &[(&str, &str)]) -> Result<String, Error>`

发送 Content-Type 为 `application/json` 的 POST 请求，并携带自定义 Headers。若当前路由配置了 `routes.rate_limit`，此函数也会缓存响应；缓存键由 URL 与 Headers 生成。

### client_with_cookie()

**签名**: `pub fn client_with_cookie() -> Result<reqwest::Client, Error>`

构建一个启用了 `cookie_store(true)` 的 `reqwest::Client` 实例（独立于全局共享 Client），用于需要带 Cookie 维持会话的场景。

### fetch_browser_get()

**签名**: `pub async fn fetch_browser_get(url: &str) -> Result<String, Error>`

带浏览器 TLS 指纹伪装的 GET 请求（绕过 Cloudflare 等反爬），默认使用 `chrome124` profile。

### fetch_browser_get_with_profile()

**签名**: `pub async fn fetch_browser_get_with_profile(url: &str, profile: &str) -> Result<String, Error>`

同上，但可指定 curl-impersonate 的 profile（如 `chrome110` / `edge99`，某些站点仅对特定旧指纹放行）。

### fetch_browser_get_with_headers()

**签名**: `pub async fn fetch_browser_get_with_headers(url: &str, headers: &[(&str, &str)]) -> Result<String, Error>`

带浏览器指纹伪装，并携带自定义 Headers 的 GET 请求（默认 `chrome124`）。

### fetch_browser_get_with_headers_profile()

**签名**: `pub async fn fetch_browser_get_with_headers_profile(url: &str, headers: &[(&str, &str)], profile: &str) -> Result<String, Error>`

带浏览器指纹伪装 + 自定义 Headers + 指定 profile 的 GET 请求。

> **注意**：`fetch_browser_get*` 依赖 `curl-impersonate-cli`（已启用其 `download` feature），首次调用会自动下载预编译的 curl-impersonate 二进制，之后复用。

### HttpError

**签名**: `pub struct HttpError { pub status: u16, pub message: String }`

自定义错误类型，可携带 HTTP 状态码。路由中可用 `HttpError::bad_request(msg)`、`HttpError::not_found(msg)`、`HttpError::bad_gateway(msg)` 构造。渲染层会优先使用 `HttpError` 的 `status` 作为响应状态码、`message` 作为正文（否则默认 500）。

---

## 序列化类

### req_param()

**签名**: `pub fn req_param(params: &HashMap<String, String>, key: &str, desc: &str) -> Result<String, Error>`

取必填参数：存在且非空时返回其值，否则返回错误 `Params should contain key (desc)`。

### req_optional()

**签名**: `pub fn req_optional(params: &HashMap<String, String>, key: &str) -> Option<String>`

取可选参数，缺失返回 `None`。

### req_usize()

**签名**: `pub fn req_usize(params: &HashMap<String, String>, key: &str, desc: &str) -> Result<usize, Error>`

取必填参数并要求解析为 `usize`，失败返回错误说明。

### opt_usize()

**签名**: `pub fn opt_usize(params: &HashMap<String, String>, key: &str, default: usize) -> usize`

取可选整数参数，缺失或解析失败返回 `default`。

### params_to_hashmap()

**签名**: `pub fn params_to_hashmap(query: &str) -> HashMap<String, String>`

将 `key1=value1&key2=value2` 格式参数字符串解析为 `HashMap`。

**用在**: `connect::handle_connection()` 中解析 URL 查询参数。

### hashmap_to_params()

**签名**: `pub fn hashmap_to_params(hashmap: HashMap<String, String>) -> String`

将 `HashMap` 序列化为 `key1=value1&key2=value2` 格式字符串。

---

## 时间类

### now()

**签名**: `pub fn now() -> String`

返回当前时间的 RSS 标准格式：`Sat, 11 Jul 2026 12:00:00 +0800`

**用在**: 路由中设置 RSS Item 的 `pub_date` 字段。

### chinese_date_to_parse()

**签名**: `pub fn chinese_date_to_parse(input: &str) -> Option<String>`

将中文日期格式 `x月y日` 解析为 RSS 标准时间格式。年份取当前年份。

示例：`"7月11日"` → `"Sat, 11 Jul 2026 00:00:00 +0800"`

### timestamp_to_rss()

**签名**: `pub fn timestamp_to_rss(ts: i64) -> String`

将 Unix 时间戳（i64）转换为 RSS 标准时间格式。

### datetime_str_to_rss()

**签名**: `pub fn datetime_str_to_rss(datetime_str: &str) -> Option<String>`

将 `"YYYY-MM-DD HH:MM:SS"` 格式的字符串转换为 RSS 标准时间格式。**输入视为东八区本地时间**（不做偏移，直接附加 +0800）。

示例：`"2026-07-11 12:00:00"` → `"Sat, 11 Jul 2026 12:00:00 +0800"`

注意：若来源时间是 UTC，请改用 `utc_str_to_rss`。

### utc_str_to_rss()

**签名**: `pub fn utc_str_to_rss(datetime_str: &str) -> Option<String>`

将 `"YYYY-MM-DD HH:MM:SS"` 格式的字符串转换为 RSS 标准时间格式。**输入视为 UTC 时间**，自动换算为东八区（+0800）后再输出。

示例：`"2026-07-11 12:00:00"` → `"Sat, 11 Jul 2026 20:00:00 +0800"`

适用于带 `Z` 后缀的 ISO 时间（如 `datePublished`），调用前先 `s.replace('T', " ").replace('Z', "")` 归一化，参见 `apnews_topics` 的用法。

### rfc3339_to_rss()

**签名**: `pub fn rfc3339_to_rss(s: &str) -> String`

将 RFC 3339 格式字符串（如 `2026-07-11T12:00:00+08:00`）转换为 RSS 标准时间格式。

### rfc3339_to_rss_utc()

**签名**: `pub fn rfc3339_to_rss_utc(s: &str) -> String`

同上，但输入视为 UTC 时间，输出换算为东八区（+0800）。

### rfc2822_to_rss()

**签名**: `pub fn rfc2822_to_rss(s: &str) -> String`

将 RFC 2822 格式（如 `Sat, 11 Jul 2026 12:00:00 +0800`）转换为 RSS 标准时间格式。

### date_str_to_rss()

**签名**: `pub fn date_str_to_rss(date_str: &str, fmt: &str, offset: &str) -> Option<String>`

按自定义 `fmt` 解析日期字符串，并按 `offset`（如 `+0800`）校正时区后输出 RSS 标准时间格式。

---

## 字符类

### no_double_quotes()

**签名**: `pub fn no_double_quotes(s: String) -> String`

去除字符串首尾的双引号。

**用在**: 路由中清理从 JSON 提取的字符串值，因为 `serde_json::Value::to_string()` 会给字符串加双引号。

### strip_script_style()

**签名**: `pub fn strip_script_style(html: &str) -> String`

移除 HTML 中所有 `<script>` 与 `<style>` 标签（含内容），返回处理后的文本。抓详情页正文前先过一遍这个函数，可以避免把脚本/样式残留带进 RSS 描述。

### env_search()

**签名**: `pub fn env_search(s: &str) -> Option<String>`

查找环境变量值，找到返回 `Some(val)`，找不到返回 `None`。

---

## 工具类

### parse_bool()

**签名**: `pub fn parse_bool(value: Option<&String>, default: bool) -> bool`

将字符串值解析为布尔值。支持 `"1"` / `"true"` / `"True"` → `true`，`"0"` / `"false"` / `"False"` → `false`，其他值尝试 `parse()`，`None` 返回 `default`。

### load_cookie_header_for_url() / cookie_header_for_url()

**签名**: `pub fn load_cookie_header_for_url(url: &str) -> Result<Option<String>>`  
**签名**: `pub fn cookie_header_for_url(url: &str) -> Option<String>`

按目标 URL（scheme/host/path）从二进制同目录的 `cookies.json` 筛选 Cookie，返回 `name=value; ...`。同时应用 `[cookie]` 的 `include/exclude/ignore_expired` 规则；`cookie_header_for_url()` 是前者忽略错误（并记录 warn）的便捷封装。Cookie 不会自动注入所有请求，只有需要登录态的路由显式调用并把结果放进请求头。

### resolve_url()

**签名**: `pub fn resolve_url(href: &str, base: &str) -> String`

将相对链接解析为绝对 URL（`base` 为页面地址）。支持 `//` 协议相对、`/` 根相对、`../` 等形式的解析。

### truncate()

**签名**: `pub fn truncate(s: &str, n: usize) -> String`

将字符串截断到最多 `n` 个字符（按 `char` 计数，避免截断多字节 UTF-8），超出部分以单个省略号 `…` 结尾。

### sanitize_xml_text()

**签名**: `pub fn sanitize_xml_text(s: &str) -> String`

过滤 XML 1.0 不允许的字符（如上游正文偶发的 `\x05` / `\x1E` 控制字符），避免生成的 RSS 无法被 XML 解析器读取。制表、换行、回车及合法 Unicode 字符保留。

### FFI 字符串转换辅助函数

`string_to_cstring(s: &str, allow_empty: bool) -> *mut c_char` 将 Rust 字符串分配为 NUL 结尾的 C 字符串，供 C ABI 返回值使用。`allow_empty` 为 `false` 且输入为空时，返回 `"Internal Server Error"`；输入含内嵌 NUL 字符时返回空指针。非空返回指针由 Rust 分配，调用方必须交给对应的 Rust 释放函数；不要使用 C/C++ 的 `free` 或 `delete`。

`cstring_to_string(ptr: *const c_char) -> String` 将有效的 NUL 结尾 C 字符串复制为 Rust `String`，不会释放或修改输入内存。空指针会转换为空字符串。传入非空指针时，调用方必须保证它指向可读且以 NUL 结尾的有效 C 字符串。

一般路由开发无需直接调用这两个函数；C/C++ 接口及其内存所有权约定见 [FFI 调用说明](ffi_cn.md)。

---

## HTML 列表页抓取（实战）

很多上游（官方博客、新闻列表）没有 RSS，只能抓服务端渲染的 HTML。这类路由的固定套路是：**抓列表页 → scraper 解析出纯数据 → 逐条构建 RSS Item → 组装 Channel**。

### 1. 只抓列表页、只解析一次

列表页通常已经包含标题、链接、日期、摘要，**不要**再去抓详情页——既慢又容易触发上游限流。参考 `cohere_blog`、`groq_blog`、`fireworks_blog`、`cognition_blog`：

```rust
use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use rss::*;
use scraper::{Html, Selector};
use std::collections::HashMap;

pub async fn get(_para: HashMap<String, String>) -> Result<String, Error> {
    let url = "https://example.com/blog";
    let html = fetch_reqwest_get_with_retry(url, &[("User-Agent", UA_CHROME)]).await?;
    let doc = Html::parse_document(&html);

    // 选择器集中定义，便于上游改版时快速定位
    let card_sel = Selector::parse("li.post-card").map_err(|_| anyhow!("选择器无效"))?;
    let title_sel = Selector::parse("h2").map_err(|_| anyhow!("选择器无效"))?;
    let date_sel = Selector::parse("time[datetime]").map_err(|_| anyhow!("选择器无效"))?;

    let mut item_vec = Vec::new();
    for card in doc.select(&card_sel) {
        let Some(href) = card.value().attr("data-href") else { continue };
        let title = card.select(&title_sel).next()
            .map(|el| el.text().collect::<String>().trim().to_string())
            .unwrap_or_default();
        if title.is_empty() { continue; }
        // datetime 属性是 ISO 日期时，取前 10 位按 %Y-%m-%d 解析
        let pub_date = card.select(&date_sel).next()
            .and_then(|el| el.value().attr("datetime"))
            .and_then(|s| date_str_to_rss(&s[..10], "%Y-%m-%d", "+0000"));
        // ...
    }
    // 组装 Channel 后返回 channel.to_string()
}
```

### 2. 相对链接必须用 `resolve_url()`

列表页里的 `href` 常常是 `/blog/xxx` 这种根相对路径，直接塞进 RSS 会让阅读器打不开。用 `resolve_url(href, 页面地址)` 转成绝对 URL：

```rust
let link = resolve_url(href, url);
```

### 3. 日期解析：优先用现成 helper

| 上游日期形态 | 推荐函数 |
|---|---|
| `2026-12-03`（纯日期） | `date_str_to_rss(s, "%Y-%m-%d", "+0000")` |
| `2026-12-03T12:00:00Z`（ISO/UTC） | `rfc3339_to_rss_utc(s)` 或先归一化再 `utc_str_to_rss()` |
| `20 OCT, 2026` / `Dec 3, 2026` | `date_str_to_rss(s, "%d %b, %Y", "+0000")`（大小写不敏感时先 `to_lowercase()`） |
| 时间戳（秒/毫秒） | `timestamp_to_rss(ts)` |
| 实在解析不了 | `now()` 兜底，别让整条路由失败 |

### 4. 排序与去重

列表页常把置顶/精选文章排在最前，导致 feed 顺序不稳定。构建完 `item_vec` 后按 `pub_date` 倒序排一次：

```rust
item_vec.sort_by(|a, b| {
    let key = |i: &Item| i.pub_date()
        .and_then(|s| chrono::DateTime::parse_from_rfc2822(s).ok())
        .map(|d| d.timestamp());
    key(b).cmp(&key(a))
});
```

同一篇文章有时会出现带/不带尾斜杠、带 `?utm=` 参数的多个链接，用 `HashSet<String>` 按归一化后的 link 去重。

### 5. 输出前清洗

标题、摘要里可能混入上游的控制字符，会让 RSS 变成非法 XML。构建 `title` / `description` 时过一遍 `sanitize_xml_text()`：

```rust
.title(Some(sanitize_xml_text(&title)))
.description(Some(sanitize_xml_text(&description)))
```

### 6. 偶发连接失败用 `fetch_reqwest_get_with_retry()`

部分上游（或对数据中心 IP）会间歇性断连/TLS 抖动，普通 `fetch_reqwest_get()` 一次失败就整条 500。对这类站点改用 `fetch_reqwest_get_with_retry()`（失败隔 2 秒重试一次），能显著降低 500 概率。参考 `fireworks_blog`、`cohere_blog`。

---

## 开发者提示

- 路由中必须导入 `use crate::easyuser::*;`
- 从 JSON 提取字符串后记得用 `no_double_quotes()` 清理
- 需要登录态时调用 `cookie_header_for_url(&url)`，按请求 URL 筛选（域名/路径/secure + `[cookie]` 规则）后显式放入 `Cookie` 请求头；普通路由不会自动携带 Cookie
- **所有 fetch 调用都要加 `.await`**（`async fn`），且不要在持有 scraper 的 `Html`/`Selector`/`ElementRef` 时跨 `.await`（它们不是 `Send`），详见 `new_router_cn.md` 的同步转异步章节
- HTML 列表页优先只抓列表、不抓详情；相对链接用 `resolve_url()`，日期用现成 helper，输出前用 `sanitize_xml_text()` 清洗
- 对间歇性断连的站点用 `fetch_reqwest_get_with_retry()`；被 Cloudflare 等按 TLS 指纹拦截的站点用 `fetch_browser_get*()`