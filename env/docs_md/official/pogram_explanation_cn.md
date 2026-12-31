本文由AI撰写，但其他不是哦！
# 入口函数 - main.rs

## 入口函数

**`src/main.rs:14` — `#[tokio::main] async fn main()`** 是整个程序的入口。

## 功能流程

1. **配置初始化**：调用 `config::init()` 确保 `config.toml` 存在
2. **命令行参数处理**：
   - `docs` → 生成 HTML 文档（需启用 `docs` feature）
   - `cookie <BROWSER>` → 导出浏览器 Cookie（需启用 `cookie` feature）
   - 其他管理命令（如 `list`、`change_port`）执行后退出
3. **启动服务器**：没有管理命令时，绑定 `127.0.0.1:<server.port>`（默认 `7878`），使用 `tokio` 异步运行时并为每个连接创建任务；请求处理由信号量限制并发。Unix 平台配置 `server.unix_socket` 后还会监听对应的 AF_UNIX 地址
4. **请求处理**：每个连接由 `connect::handle_connection()` 处理，支持 GET 和 HEAD 请求

## 本地构建与运行

在仓库根目录构建 release 版本，并将程序放入运行目录：

```sh
cargo build --release
cp target/release/rssust env/rssust
```

运行目录需要包含二进制和资源目录。首次启动前可生成 HTML 文档；Cookie 导出是可选步骤：

```sh
./env/rssust docs
# 可选：从本机 Firefox 导出 Cookie
./env/rssust cookie firefox
```

不带子命令即可启动服务：

```sh
./env/rssust
```

默认监听 `127.0.0.1:7878`，本机可访问 `http://127.0.0.1:7878/`。服务默认只绑定回环地址，不直接对局域网或公网开放。按 `Ctrl+C` 可正常停止服务；Unix 平台也响应 SIGTERM。

配置文件 `config.toml` 位于二进制同目录，首次运行时自动创建。常见管理命令如下：

```sh
./env/rssust --help                 # 查看全部命令
./env/rssust show_config            # 查看当前配置（config / print_config 同义）
./env/rssust change_port 8080       # 修改监听端口
./env/rssust list                   # 列出路由及启用状态
./env/rssust disable bilibili_dynamic
./env/rssust enable bilibili_dynamic
./env/rssust switch_page_state      # 切换 /status 状态路由
./env/rssust check /github_trending # 本地执行路由，输出耗时/条目数/错误
./env/rssust clear_cache            # 清空内存中的上游响应缓存
./env/rssust reload_config          # 重载 config.toml 的安全项
./env/rssust docs                   # 生成 docs/ HTML（docs generate 同义）
./env/rssust docs download          # 下载与当前版本匹配的预构建文档
```

管理命令执行完会退出，不会顺带启动 HTTP 服务。`docs` 和 `cookie` 子命令分别要求编译时启用对应 feature；默认 feature 集合已包含两者。`docs download` 需要 `docs-download` feature（GitHub Actions 发布构建已启用）。

运行中的服务在 Unix 平台还可通过信号维护：`SIGHUP` 重载配置安全项（`routes.disabled`、`routes.rate_limit`、`server.timeout`、`server.status_route`、`cookie.origins/include/exclude/ignore_expired`），`SIGUSR1` 清空内存中的上游响应缓存。`server.port`、`server.unix_socket`、`server.max_concurrent` 需重启才生效。

## 架构图

```
用户 HTTP 请求
    ↓
TcpListener(127.0.0.1:7878)  (tokio::spawn 每个连接一个任务)
    ↓  (Semaphore 并发限流)
handle_connection(stream)
    ↓
解析 HTTP 请求头 (GET /xxx?key=val HTTP/1.1)  + keep-alive 处理
    ↓
root_rules(url, params)
    ├── "/"          → show_index_doc().await   → index.html
    ├── "/favicon.ico" → serve_static(...)      → 图标文件
    ├── "/docs/*"    → serve_static(...)        → 文档 HTML
    ├── "/index/*"   → serve_static(...)        → 静态资源
    ├── "/status"    → 内联生成 JSON 状态（路由数/缓存/请求统计，默认关闭，需 [server] status_route = true）
    └── 其他路由       → request_rules(url, params).await
                          ├── 检查 routes.disabled → 禁用则 404
                          ├── 检查 routes.rate_limit → 缓存命中则直接复用
                          └── route_dispatch(url, params).await
                                └── 路由器名::get(params).await  → RSS XML
```

## 环境目录结构

二进制运行所需的目录结构：

```
env/
├── config.toml       # 配置文件（自动创建）
├── cookies.json      # Cookie 文件（可选）
├── index/
│   ├── favicon.ico   # 站点图标
│   └── index.html    # 首页
├── docs/
│   ├── 404.html      # 文档未找到时的回退页面
│   └── ...           # rssust docs 生成的 HTML 文档
├── docs_md/          # Markdown 文档源文件
│   ├── official/     # 官方文档（含自动生成的 routes.md 路由清单）
│   ├── SUMMARY.md    # 导航目录（rssust docs 自动生成）
│   └── 路由名.md     # 各路由的文档
├── scripts/          # rhai 脚本路由（可选，scripts feature）
└── rssust            # 编译后的二进制
```

## easyuser 公共辅助函数

路由共用的抓取、参数解析、Cookie、日期、内容处理及 FFI 字符串工具，
由 `src/easyuser.rs` 兼容门面统一导出；具体实现分别位于 `src/easyuser/` 下的
`http`、`params`、`cookies`、`datetime`、`content`、`ffi` 和 `error` 模块。
已有路由继续使用 `use crate::easyuser::*;`，无需更改导入路径。

Reqwest helper 只报告请求或正文读取错误；上游 HTTP 4xx/5xx 响应仍按现有行为返回正文，
并不自动转换为错误。调用方需根据上游正文自行判断业务结果。

# 库与 FFI

`Cargo.toml` 将同一个 crate 构建为 `rlib` 和 `cdylib`：

- `rlib` 用于 Rust 二进制和其他 Rust crate 链接。
- `cdylib` 用于 C ABI 动态库。Linux 下通常生成 `target/release/librssust.so`，可由 C/C++ 等语言加载。

FFI 导出位于 `src/lib.rs` 的 `extern_bindings` 模块：

- `request_from_ffi(const char *request)` 同步执行路由请求，输入为借用的 NUL 结尾字符串，格式为 `/路由名?key=value`；空指针按空字符串处理。
- 返回 `Report { status: i32, message: *mut c_char }`。成功时状态码为 200；路由错误使用对应的 HTTP 状态码（如未注册路由为 404），其他错误或 panic 返回 500。
- `message` 由 Rust 分配，必须且只能调用一次 `free_report_message()` 释放；不能用 C/C++ 的 `free` 或 `delete`。输入字符串仍由调用方管理。
- FFI 边界使用 `catch_unwind` 捕获可展开的 panic，并返回 500。进程中止或其他无法展开的故障不在此保障范围内。

从仓库根目录构建动态库：

```sh
cargo build --release --lib
```

完整的 C/C++ 声明、示例和所有权说明见 [FFI 调用说明](ffi_cn.md)。

# crawler 模块 — 已移除

> **注意**：早期的 `crawler` 模块（Obscura 无头浏览器实例与 Cookie 生命周期管理）已从 `src/lib.rs` 完全移除，当前代码中已不存在（包括注释掉的旧实现）。
> 现在页面抓取由 `easyuser` 的 `fetch_reqwest_*` 系列函数（reqwest 普通 HTTP）负责；遇到按 TLS 指纹反爬的站点（如 Cloudflare），使用 `fetch_browser_get*` 系列（基于 curl-impersonate-cli 的浏览器指纹伪装）。

# connect 模块 - lib.rs

## 位置

`src/lib.rs` 中的 `pub mod connect` 模块。

## 核心函数

### handle_connection()

**签名**: `pub async fn handle_connection<S>(stream: S)`，其中 `S: AsyncRead + AsyncWrite + Unpin`

这是每个连接的 HTTP 处理入口，基于 Tokio 异步 IO，可处理 TCP 流和 Unix domain socket 流：

1. 用 `read_head()` 从 TCP 流读取完整请求头（直到 `\r\n\r\n`），超过 30 秒无数据返回 `TimedOut`
2. 解析 HTTP 请求行，只接受 GET 和 HEAD 方法
3. 解析 URL 中的查询参数：
   - 如果 URL 包含 `?`，用 `split_once('?')` 分割路径和查询字符串
   - 查询字符串通过 `params_to_hashmap()` 转为 `HashMap`
4. 判断 keep-alive：仅文档/静态路由（`/`、`/docs/*`、`/index/*`、`/favicon.ico`）保持连接，其余动态路由一律 `Connection: close`
5. 获取 `Semaphore` 许可后，用 `tokio::spawn` 将请求任务调度到 worker 线程，调用 `root_rules(path, params).await` 获取响应
6. 根据 `ShowToUser` 枚举类型构建 HTTP 响应：
   - `ShowToUser::Html` → `Content-Type: text/html`
   - `ShowToUser::Json` → `Content-Type: application/json`
   - `ShowToUser::Rss` → `Content-Type: application/xml`
   - `ShowToUser::File` → 对应的 MIME 类型（css/js/svg/png 等）
7. 写回 TCP 流；keep-alive 下循环读取下一个请求（`buf.drain(..head_len)` 复用缓冲）

### read_head()

**签名**: `async fn read_head<S>(stream: &mut S, buf: &mut Vec<u8>) -> std::io::Result<Option<usize>>`

读取完整请求头，最大长度为 16 KiB。返回 `Ok(None)` 表示对端干净关闭；`Err(TimedOut)` 表示读取空闲超时（30 秒）；`Err(UnexpectedEof)` 表示请求头未读完整时连接关闭。

### parse_keep_alive()

**签名**: `fn parse_keep_alive(head: &str, version: &str) -> bool`

解析 `Connection` 头，字段名和 token 大小写不敏感，并支持逗号分隔的多个 token。HTTP/1.1 默认 keep-alive（除非出现 `close`）；HTTP/1.0 需出现 `keep-alive`，且不能同时出现 `close`。

### show_index_doc()

**签名**: `pub async fn show_index_doc() -> Result<String, Error>`

读取二进制同目录下的 `index/index.html` 文件，返回 HTML 字符串。

### show_doc()

**签名**: `pub async fn show_doc(path: &str) -> Result<String, Error>`

读取二进制同目录下的文档 HTML 文件（如 `/docs/new_router_cn.html` → 读取 `docs/new_router_cn.html`）。目录路径会读取其中的 `index.html`；请求路径无效或文件不可读时尝试返回 `docs/404.html`。

### serve_static() 与 mime_type()

`serve_static()` 按路径读取文档 HTML 或二进制静态资源；`mime_type()` 根据扩展名识别 CSS、JavaScript、图片、字体、JSON 和 XML。未知扩展名按 HTML 处理。

## ShowToUser 枚举

定义在 `request_rules.rs` 中，但被 connect 模块使用：

```rust
pub enum ShowToUser {
    Html { res: Result<String, Error> },
    Json { res: Result<String, Error> },
    Rss { res: Result<String, Error> },
    File { res: Result<Vec<u8>, Error>, content_type: String },
}
```

- `Html` — 返回 HTML 页面（首页、文档页面、错误页面）
- `Json` — 返回 JSON 数据（如 `/status`）
- `Rss` — 返回 RSS XML（路由器的输出）
- `File` — 返回静态文件（CSS/JS/图片/字体等）

# 路由注册表 - request_rules.rs

## 位置

`src/request_rules.rs`

## 概述

这是整个项目的路由调度中心。负责将 URL 路径分发给对应的处理器，并封装返回格式。

## ShowToUser 枚举

```rust
pub enum ShowToUser {
    Html { res: Result<String, Error> },
    Json { res: Result<String, Error> },
    Rss { res: Result<String, Error> },
    File { res: Result<Vec<u8>, Error>, content_type: String },
}
```

- `Html` — 返回 HTML 页面
- `Json` — 返回 JSON 数据
- `Rss` — 返回 RSS XML
- `File` — 返回静态文件

## 核心函数

### root_rules()

**签名**: `pub async fn root_rules(first_part: &str, second_part: HashMap<String, String>) -> ShowToUser`

一级路由分发函数：

| URL 路径 | 处理器 | 返回类型 |
|----------|--------|----------|
| `"/"` | `show_index_doc()` | `ShowToUser::Html` |
| `"/favicon.ico"` | `serve_static("/index/favicon.ico")` | `ShowToUser::File` |
| 以 `"/docs/"` 或 `"/index/"` 开头 | `serve_static(path)` | `ShowToUser::Html` 或 `ShowToUser::File` |
| `"/status"` | 内联生成 JSON：`{"status":"ok","uptime_secs":...,"routes":ROUTE_COUNT,"cache_entries":...,"requests":...,"failures":...,"every_requests":...}`。**默认关闭**：未在 `config.toml` 的 `[server]` 设置 `status_route = true` 时返回 404 | `ShowToUser::Json` |
| 其他 | `request_rules()` | `ShowToUser::Rss` 或 `Html(错误)` |

### request_rules()

**签名**: `pub async fn request_rules(url: &str, parameters: HashMap<String, String>) -> Result<String, anyhow::Error>`

二级路由分发入口，先做两层前置检查，再交给 `route_dispatch()`：

1. **禁用检查**：`is_route_disabled(url)` 命中 `config.toml` 的 `routes.disabled` 列表 → 直接返回 `HttpError::not_found("404NotFound")`
2. **限速缓存**：`rate_limit_secs(url)` 读取 `routes.rate_limit` 配置，若有值则开启缓存作用域（`with_cache_scope`）——缓存间隔内的重复请求直接复用上次响应，生成失败时自动清理缓存
3. **分发**：调用 `route_dispatch(url, parameters).await`

### route_dispatch() 与 routes! 宏

`route_dispatch()` 由文件顶部的 `routes!` 宏自动生成。宏展开后定义三个东西：

- `pub const ROUTES: &[&str]` — 全部已注册路由路径的数组（供 `/status` 统计 `ROUTE_COUNT` 等使用）
- `pub const ROUTE_COUNT: usize` — 路由总数
- `pub async fn route_dispatch(url: &str, parameters: HashMap<String, String>) -> Result<String, anyhow::Error>` — 用 `match url` 把路径分发到对应的 `路由器名::get()`

宏观展开后的等价代码形如：

```rust
pub async fn route_dispatch(
    url: &str,
    parameters: HashMap<String, String>,
) -> Result<String, anyhow::Error> {
    match url {
        "/bilibili_weekly" => bilibili_weekly::get(parameters.clone()).await,
        "/bilibili_dynamic" => bilibili_dynamic::get(parameters.clone()).await,
        // ... 其他路由（由 routes! 宏展开）
        _ => {
            warn!("Unregistered route: {}", url);
            Err(HttpError::not_found("404NotFound").into())
        }
    }
}
```

实际代码中不需要手写 `match`，只需在 `request_rules.rs` 的 `routes! { ... }` 块里按字母序加一条 `("/你的路由名", 你的路由名),`，宏会自动生成上述分发逻辑。未注册的路径由 `route_dispatch` 兜底返回 404。

## 如何添加新路由

参考 `new_router_cn.md`，步骤：

1. 在 `src/router/` 下新建 `.rs` 文件，实现 `pub async fn get(para: HashMap<String,String>) -> Result<String, Error>`
2. 在 `src/router/mod.rs` 中添加 `pub mod 你的路由名;`
3. 在 `src/request_rules.rs` 的 `routes! { ... }` 块中按字母序添加 `("/你的路由名", 你的路由名),` 条目（路径与模块名要一致）
4. 在 `env/docs_md/` 下编写对应的路由文档 `.md` 文件
5. 运行 `./env/rssust docs` 重新生成 SUMMARY（自动注册导航）与 `official/routes.md` 路由清单（并做三方对账，缺漏输出 `DOC-ISS`）

> 抓取 HTML 列表页（无官方 RSS 的博客/新闻站）的完整套路、日期解析、排序去重与清洗，见 [easyuser_cn.md](easyuser_cn.md) 的「HTML 列表页抓取（实战）」章节。可参考 `cohere_blog`、`groq_blog`、`fireworks_blog`、`cognition_blog` 四个路由的实现。

# 文档生成器 - doc.rs

## 位置

`src/doc.rs`

## 概述

将 `docs_md/` 目录下的 Markdown 文件批量转换为带样式的 HTML 文档页面。在终端中执行 `./env/rssust docs` 触发。

## 核心函数

### doc_generate()

**签名**: `pub fn doc_generate() -> Result<(), Error>`

#### 执行流程

1. **定位目录**：以二进制文件所在目录为基础，输入目录为 `./docs_md`，输出目录为 `./docs`
2. **生成 SUMMARY.md**：自动扫描 `docs_md/` 下的所有 `.md` 文件，按分类生成导航目录（官方文档 → 路由文档）
3. **生成路由清单**：调用 `generate_api_file()` 自动重写 `official/routes.md`——读取每个路由文档的 `**Introduction:**` 字段，按 `#### 分组` 归类输出 `<a>` 链接清单（分组信息取自旧版 `routes.md`，新路由默认归入 `Other`）
4. **三方对账**：调用 `check_route_consistency()` 比对 `src/router/mod.rs` 的 `pub mod` 声明、`src/request_rules.rs` 的 `routes!` 块、`docs_md/路由名.md` 文档三方路由集合，并校验每份路由文档的 `Router-name` / `Address` / `Introduction` / `Parameter` / `Environment Variables` 字段，任何缺漏会输出 `DOC-ISS` 日志并使命令返回非零
5. **转换**：使用 `mdbook` 库将 Markdown 转为 HTML
6. **后处理**：
   - 将 `official/` 子目录下的 HTML 提升到 `docs/` 根目录；
   - 修复所有 HTML/JS 中的资源与页面链接路径（`official/` 前缀、`../css`、`../xxx.html` 等，保留 API 示例链接 `../路由名?x=...` 的 `../` 以指向根路由）