//! Rssust 的库入口，导出配置、路由、HTTP 服务及可选功能模块。
//!
//! [`connect`] 提供异步 HTTP 连接处理和静态资源服务；[`extern_bindings`] 提供
//! 面向 C ABI 的同步路由接口。二进制入口和运行方式见项目的程序运行说明。

pub mod cli;
pub mod config;
#[cfg(feature = "cookie")]
pub mod cookies;
#[cfg(feature = "docs")]
pub mod doc;
pub mod easyuser;
#[cfg(feature = "ffi-dynamic")]
pub mod ffi_bridge;
#[cfg(feature = "ffi-dynamic")]
pub mod ffi_hooks;
#[cfg(feature = "ffi-plugins")]
pub mod ffi_plugins;
pub mod logger;
pub mod rate_limit;
pub mod request_rules;
pub mod router;
#[cfg(feature = "scripts")]
pub mod scripts;
pub mod stats;

/// HTTP 连接处理、响应渲染和静态资源读取。
///
/// 连接处理器接受 Tokio 异步读写流，可用于 TCP 和 Unix domain socket。
pub mod connect {
    use crate::easyuser::HttpError;
    use crate::request_rules::*;
    use anyhow::{Context, Error, anyhow};
    use std::env;
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;
    use std::time::Duration;
    use tokio::fs;
    use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
    use tokio::sync::Semaphore;
    use tracing::{debug, info, warn};

    const MAX_HEAD_SIZE: usize = 16 * 1024;
    const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

    /// 返回全局请求并发信号量，并在首次调用时记录并发上限。
    fn semaphore() -> &'static Semaphore {
        static SEM: OnceLock<Semaphore> = OnceLock::new();
        SEM.get_or_init(|| {
            let permits = crate::config::max_concurrent() as usize;
            info!("Concurrency limit: {} permits", permits);
            Semaphore::new(permits)
        })
    }

    /// 在一个异步流上处理 HTTP 请求，直到连接关闭或请求要求关闭连接。
    ///
    /// 仅接受 GET 和 HEAD 请求；文档与静态资源路由可使用 keep-alive，
    /// 动态路由在响应后关闭连接。
    pub async fn handle_connection<S>(mut stream: S)
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        let mut buf: Vec<u8> = Vec::with_capacity(1024);
        loop {
            let head_len = match read_head(&mut stream, &mut buf).await {
                Ok(Some(len)) => len,
                Ok(None) => return,
                Err(e) => {
                    match e.kind() {
                        std::io::ErrorKind::TimedOut => {
                            debug!("Idle connection timed out while reading request head");
                        }
                        std::io::ErrorKind::UnexpectedEof => {
                            debug!("Client closed connection before request head completed");
                        }
                        _ => warn!("Failed to read request head: {}", e),
                    }
                    return;
                }
            };
            let head_str = match std::str::from_utf8(&buf[..head_len]) {
                Ok(s) => s,
                Err(_) => {
                    warn!("Request head is not valid UTF-8");
                    if let Err(e) = write_response(
                        &mut stream,
                        400,
                        "text/plain; charset=utf-8",
                        b"Bad Request",
                        false,
                        true,
                    )
                    .await
                    {
                        warn!("Failed to write response: {}", e);
                    }
                    return;
                }
            };
            let (method, target, version) = match parse_request_line(head_str) {
                Some(t) => t,
                None => {
                    warn!("Malformed request line");
                    if let Err(e) = write_response(
                        &mut stream,
                        400,
                        "text/plain; charset=utf-8",
                        b"Bad Request",
                        false,
                        true,
                    )
                    .await
                    {
                        warn!("Failed to write response: {}", e);
                    }
                    return;
                }
            };
            if method != "GET" && method != "HEAD" {
                if let Err(e) = write_response(
                    &mut stream,
                    405,
                    "text/plain; charset=utf-8",
                    b"Method Not Allowed",
                    false,
                    true,
                )
                .await
                {
                    warn!("Failed to write response: {}", e);
                }
                return;
            }
            let version = version.to_string();

            let (path, params) = crate::easyuser::parse_request_target(target);
            info!("Received request: {} params: {:?}", path, params);
            crate::stats::inc_request();
            let start = std::time::Instant::now();

            //保持连接（keep-alive）仅对文档/静态资源生效，其它动态路由一律关闭
            let is_doc_route = path == "/"
                || path.starts_with("/docs/")
                || path.starts_with("/index/")
                || path == "/favicon.ico";
            let keep_alive = is_doc_route && parse_keep_alive(head_str, &version);

            let _permit = match semaphore().acquire().await {
                Ok(p) => p,
                Err(_) => {
                    warn!("Semaphore closed");
                    return;
                }
            };

            // 路由执行 + 响应渲染放到单独 task：
            // - 外层已拿到 _permit，这里最多同时跑 max_concurrent 个
            // - 这里会一直 await 等结果，不会“超时截断”；超时来自上游 HTTP 请求
            // - 若子任务 panic，join 会返回 Err，下面兜底成 500
            let path_owned = path.clone();
            let result = tokio::spawn(async move {
                let resp = root_rules(&path_owned, params).await;
                render(resp)
            })
            .await;
            let (status, content_type, body) = match result {
                Ok(r) => r,
                Err(e) => {
                    warn!("Task join failed: {}", e);
                    (
                        500,
                        "text/plain; charset=utf-8".to_string(),
                        format!("Internal Server Error: {}", e).into_bytes(),
                    )
                }
            };

            let send_body = method != "HEAD";
            if let Err(e) = write_response(
                &mut stream,
                status,
                &content_type,
                &body,
                keep_alive,
                send_body,
            )
            .await
            {
                warn!("Failed to write response: {}", e);
                return;
            }
            if status >= 400 {
                crate::stats::inc_failure();
            }
            info!(
                "Request {} done: status={} took={:.1}ms body={}B",
                path,
                status,
                start.elapsed().as_secs_f64() * 1000.0,
                body.len()
            );

            //消耗已读请求头，剩余字节留给 keep-alive 的下一个请求
            buf.drain(..head_len);
            if !keep_alive {
                break;
            }
        }
    }

    /// 从 HTTP 请求头中提取方法、目标路径和协议版本。
    ///
    /// 若请求行未提供协议版本，则按 HTTP/1.1 处理；请求行缺少方法或目标时返回 `None`。
    fn parse_request_line(head: &str) -> Option<(&str, &str, &str)> {
        let mut parts = head.lines().next()?.split_whitespace();
        let method = parts.next()?;
        let target = parts.next()?;
        let version = parts.next().unwrap_or("HTTP/1.1");
        Some((method, target, version))
    }

    /// 读取完整请求头，直到遇到 `\r\n\r\n`。
    ///
    /// 返回 `Ok(None)` 表示对端在没有发送数据时干净关闭；`Ok(Some(len))`
    /// 表示缓冲区中完整请求头的字节数。请求头未读完整且缓冲区达到 16 KiB 时，
    /// 会返回 `InvalidData`；单次读取空闲超时为 30 秒。
    /// 未完整的请求头遇到 EOF 或读取超时也会返回相应的 I/O 错误。
    async fn read_head<S>(stream: &mut S, buf: &mut Vec<u8>) -> std::io::Result<Option<usize>>
    where
        S: AsyncRead + Unpin,
    {
        loop {
            if let Some(pos) = find_head_end(buf) {
                return Ok(Some(pos + 4));
            }
            if buf.len() >= MAX_HEAD_SIZE {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "Request head too large",
                ));
            }
            let mut tmp = [0u8; 1024];
            let n = tokio::time::timeout(IDLE_TIMEOUT, stream.read(&mut tmp))
                .await
                .map_err(|_| {
                    std::io::Error::new(std::io::ErrorKind::TimedOut, "Request head read timeout")
                })??;
            if n == 0 {
                //对端关闭连接：若缓冲为空则为干净关闭，否则是残缺请求
                if buf.is_empty() {
                    return Ok(None);
                }
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "Connection closed before request head completed",
                ));
            }
            buf.extend_from_slice(&tmp[..n]);
        }
    }

    /// 返回请求头结束标记 `\r\n\r\n` 在缓冲区中的起始位置。
    fn find_head_end(buf: &[u8]) -> Option<usize> {
        buf.windows(4).position(|w| w == b"\r\n\r\n")
    }

    /// 根据协议版本和 `Connection` 头判断是否保持连接。
    ///
    /// HTTP/1.1 默认保持连接，除非出现 `close` token；HTTP/1.0 只有出现
    /// `keep-alive` 且未出现 `close` 时才保持连接。头字段名和 token 不区分大小写。
    fn parse_keep_alive(head: &str, version: &str) -> bool {
        let mut close = false;
        let mut keep = false;
        // Connection 可包含逗号分隔的多个 token，字段名和值均不区分大小写。
        for token in head
            .lines()
            .filter_map(|line| line.split_once(':'))
            .filter(|(key, _)| key.trim().eq_ignore_ascii_case("connection"))
            .flat_map(|(_, value)| value.split(',').map(str::trim))
        {
            if token.eq_ignore_ascii_case("close") {
                close = true;
            } else if token.eq_ignore_ascii_case("keep-alive") {
                keep = true;
            }
        }
        if version.starts_with("HTTP/1.1") {
            !close
        } else {
            keep && !close
        }
    }

    /// 将路由响应转换为 HTTP 状态码、Content-Type 和响应体。
    ///
    /// 成功结果使用各响应类型对应的 MIME 类型；错误由 [`error_render`] 转换。
    fn render(response: ShowToUser) -> (u16, String, Vec<u8>) {
        match response {
            ShowToUser::Html { res } => render_result(
                res,
                "text/html; charset=utf-8".to_string(),
                "HTML",
                String::into_bytes,
            ),
            ShowToUser::Json { res } => render_result(
                res,
                "application/json; charset=utf-8".to_string(),
                "JSON",
                String::into_bytes,
            ),
            ShowToUser::Rss { res } => render_result(
                res,
                "application/xml; charset=utf-8".to_string(),
                "RSS",
                String::into_bytes,
            ),
            ShowToUser::File { res, content_type } => {
                let response_type = format!("file ({content_type})");
                render_result(res, content_type, &response_type, std::convert::identity)
            }
        }
    }

    /// 编码成功响应体并统一处理错误结果。
    fn render_result<T>(
        result: Result<T, Error>,
        content_type: String,
        response_type: &str,
        into_bytes: impl FnOnce(T) -> Vec<u8>,
    ) -> (u16, String, Vec<u8>) {
        match result {
            Ok(body) => {
                let body = into_bytes(body);
                debug!("Returning {}, length {}", response_type, body.len());
                (200, content_type, body)
            }
            Err(error) => error_render(error),
        }
    }

    /// 将路由错误转换为 HTTP 响应。
    ///
    /// `anyhow::Error` 中包含 [`HttpError`] 时保留其状态码和消息；其他错误返回 500。
    fn error_render(e: Error) -> (u16, String, Vec<u8>) {
        warn!("Error requesting: {}", e);
        if let Some(he) = e.downcast_ref::<HttpError>() {
            return (
                he.status,
                "text/plain; charset=utf-8".to_string(),
                he.message.clone().into_bytes(),
            );
        }
        (
            500,
            "text/plain; charset=utf-8".to_string(),
            e.to_string().into_bytes(),
        )
    }

    /// 返回状态码对应的标准短语；未显式列出的状态码使用 `"Error"`。
    fn reason_phrase(status: u16) -> &'static str {
        match status {
            200 => "OK",
            400 => "Bad Request",
            404 => "Not Found",
            405 => "Method Not Allowed",
            431 => "Request Header Fields Too Large",
            500 => "Internal Server Error",
            502 => "Bad Gateway",
            _ => "Error",
        }
    }

    /// 将状态行、响应头和响应体写入异步流，并刷新输出。
    ///
    /// `send_body=false` 时只发送头部（用于 HEAD）。
    async fn write_response<S>(
        stream: &mut S,
        status: u16,
        content_type: &str,
        body: &[u8],
        keep_alive: bool,
        send_body: bool,
    ) -> std::io::Result<()>
    where
        S: AsyncWrite + Unpin,
    {
        let connection = if keep_alive { "keep-alive" } else { "close" };
        let head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: {}\r\n\r\n",
            status,
            reason_phrase(status),
            content_type,
            body.len(),
            connection
        );
        stream.write_all(head.as_bytes()).await?;
        if send_body {
            stream.write_all(body).await?;
        }
        stream.flush().await
    }

    /// 将相对路径安全地拼接到可执行文件目录下。
    ///
    /// 空路径、`.`/`..` 路径段以及解析后落在目录外的路径都会被拒绝。
    fn safe_join(exe_dir: &Path, rel: &str) -> Option<std::path::PathBuf> {
        let rel = rel.trim_matches('/');
        if rel.is_empty() {
            return None;
        }
        if rel.split('/').any(|seg| seg == ".." || seg == ".") {
            return None;
        }
        let joined = exe_dir.join(rel);
        let base = exe_dir
            .canonicalize()
            .unwrap_or_else(|_| exe_dir.to_path_buf());
        let norm = joined.canonicalize().unwrap_or_else(|_| joined.clone());
        if !norm.starts_with(&base) {
            return None;
        }
        Some(joined)
    }

    /// 返回当前可执行文件所在目录。
    fn executable_dir() -> Result<PathBuf, Error> {
        env::current_exe()?
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| anyhow!("Could not get executable directory"))
    }

    /// 读取可执行文件旁 `index/index.html` 中的首页内容。
    ///
    /// 文件不存在时返回带 404 状态的 [`HttpError`]；其他读取错误会作为通用错误返回。
    pub async fn show_index_doc() -> Result<String, Error> {
        let exe_dir = executable_dir()?;
        match fs::read_to_string(exe_dir.join("index/index.html")).await {
            Ok(i) => Ok(i),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(Error::from(HttpError::not_found("index.html not found")))
            }
            Err(e) => Err(anyhow!("{}:{}", "index.html", e.kind())),
        }
    }

    /// 读取可执行文件目录下的文档或 HTML 文件。
    ///
    /// 目录路径会解析为其中的 `index.html`；路径无效或文件不可读时尝试返回
    /// `docs/404.html`。传入路径不得包含 `.` 或 `..` 路径段。
    pub async fn show_doc(path: &str) -> Result<String, Error> {
        let exe_dir = executable_dir()?;

        let Some(raw) = safe_join(&exe_dir, path) else {
            return fs::read_to_string(exe_dir.join("docs/404.html"))
                .await
                .context("404 html Operation failed");
        };
        let raw = if raw.is_dir() {
            raw.join("index.html")
        } else {
            raw
        };
        match fs::read_to_string(&raw).await {
            Ok(i) => Ok(i),
            Err(_) => fs::read_to_string(exe_dir.join("docs/404.html"))
                .await
                .context("404 html Operation failed"),
        }
    }

    /// 读取可执行文件目录下的静态文件字节。
    ///
    /// 使用 [`safe_join`] 限制访问范围；不安全路径返回 404 错误。
    async fn read_file_bytes(path: &str) -> Result<Vec<u8>, Error> {
        let exe_dir = executable_dir()?;
        let raw = safe_join(&exe_dir, path)
            .ok_or_else(|| Error::from(HttpError::not_found("404NotFound")))?;
        fs::read(raw)
            .await
            .map_err(|e| anyhow!("{}:{}", path, e.kind()))
    }

    /// 根据文件扩展名返回静态资源的 MIME 类型。
    ///
    /// 未识别的扩展名按 HTML 处理；扩展名匹配区分大小写。
    pub fn mime_type(path: &str) -> &'static str {
        match path.rsplit_once('.').map(|(_, extension)| extension) {
            Some("css") => "text/css; charset=utf-8",
            Some("js") => "application/javascript; charset=utf-8",
            Some("svg") => "image/svg+xml",
            Some("png") => "image/png",
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("gif") => "image/gif",
            Some("ico") => "image/x-icon",
            Some("woff2") => "font/woff2",
            Some("woff") => "font/woff",
            Some("ttf") => "font/ttf",
            Some("json") => "application/json; charset=utf-8",
            Some("xml") => "application/xml; charset=utf-8",
            _ => "text/html; charset=utf-8",
        }
    }

    fn missing_docs_html() -> String {
        let version = env!("CARGO_PKG_VERSION");
        format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>Docs not installed</title><style>body{{font-family:system-ui,sans-serif;max-width:720px;margin:40px auto;padding:0 16px;line-height:1.6}}code,pre{{background:#f5f5f5;padding:2px 6px;border-radius:4px}}</style></head><body><h1>文档未安装 / Docs not installed</h1><p>这个发行包默认不包含文档。</p><p>自动下载（推荐）：</p><pre>rssust docs download</pre><p>或从 GitHub Releases 手动下载 <code>rssust-{version}-docs.zip</code>，解压到可执行文件同目录。</p><p>如果你是从源码构建且带 <code>docs</code> feature，也可以生成：</p><pre>rssust docs</pre></body></html>"
        )
    }

    /// 根据路径提供 HTML 文档或静态文件响应。
    ///
    /// HTML 路径交由 [`show_doc`] 读取；其他已识别 MIME 类型的资源以字节形式返回。
    /// 静态文件读取失败会返回错误响应，而不会伪装成成功的文件响应。
    pub async fn serve_static(path: &str) -> crate::request_rules::ShowToUser {
        if (path == "docs" || path.starts_with("docs/"))
            && let Ok(exe_dir) = executable_dir()
            && !exe_dir.join("docs/index.html").exists()
        {
            return crate::request_rules::ShowToUser::Html {
                res: Ok(missing_docs_html()),
            };
        }
        let mime = mime_type(path);

        if mime == "text/html; charset=utf-8" {
            return crate::request_rules::ShowToUser::Html {
                res: show_doc(path).await,
            };
        }

        let res = read_file_bytes(path).await;
        match res {
            std::result::Result::Ok(_) => crate::request_rules::ShowToUser::File {
                res,
                content_type: mime.to_string(),
            },
            std::result::Result::Err(e) => {
                warn!("Failed to read static file {}: {}", path, e);
                crate::request_rules::ShowToUser::Html {
                    res: Err(anyhow!("404 html Operation failed: {}", e)),
                }
            }
        }
    }

    #[cfg(test)]
    mod tests;
}

/// 导出供 C ABI 调用的同步路由接口。
///
/// `request_from_ffi` 返回的消息必须通过 `free_report_message` 释放。
pub mod extern_bindings {
    use crate::{
        easyuser::{HttpError, cstring_to_string, parse_request_target, string_to_cstring},
        request_rules,
    };
    use std::ffi::{CString, c_char};
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::OnceLock;
    use tokio::runtime::Runtime;

    #[repr(C)]
    pub struct Report {
        /// HTTP 风格的状态码；成功为 200。
        pub status: i32,
        /// Rust 分配的 NUL 结尾消息指针，须交给 [`free_report_message`] 释放。
        pub message: *mut c_char,
    }

    /// 返回进程内共享的 Tokio 多线程运行时。
    fn ffi_runtime() -> Result<&'static Runtime, String> {
        static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
        RUNTIME
            .get_or_init(|| Runtime::new().map_err(|error| error.to_string()))
            .as_ref()
            .map_err(Clone::clone)
    }

    /// 解析 FFI 输入并同步执行对应的路由请求。
    unsafe fn request_from_ffi_impl(ptr: *const c_char) -> Report {
        let get_link = unsafe { cstring_to_string(ptr) };
        let (path, params) = parse_request_target(&get_link);
        let runtime = match ffi_runtime() {
            Ok(runtime) => runtime,
            Err(error) => {
                return Report {
                    status: 500,
                    message: string_to_cstring(
                        &format!("Internal Server Error: failed to create Tokio runtime: {error}"),
                        false,
                    ),
                };
            }
        };
        let result = runtime.block_on(request_rules::request_rules(&path, params));
        match result {
            Ok(result) => Report {
                status: 200,
                message: string_to_cstring(&result, false),
            },
            Err(e) => {
                // 只提取一次 HttpError，普通错误仍返回统一的 500 文案。
                let (status, message) = match e.downcast_ref::<HttpError>() {
                    Some(http_error) => (http_error.status as i32, http_error.message.clone()),
                    None => (500, format!("Internal Server Error: {}", e)),
                };
                Report {
                    status,
                    message: string_to_cstring(&message, false),
                }
            }
        }
    }

    /// 将 panic payload 转换为适合返回给 FFI 调用方的错误消息。
    fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
        if let Some(message) = payload.downcast_ref::<&str>() {
            format!("Internal Server Error: panic: {}", message)
        } else if let Some(message) = payload.downcast_ref::<String>() {
            format!("Internal Server Error: panic: {}", message)
        } else {
            "Internal Server Error: panic".to_string()
        }
    }

    /// 通过 C ABI 执行一次路由请求。
    ///
    /// 输入为 NUL 结尾字符串，格式为 `/路由名?key=value`；空指针按空字符串处理。
    /// 路由错误返回相应状态码，其他错误或可捕获的 panic 返回 500。
    ///
    /// 调用方必须用 [`free_report_message`] 释放返回的非空消息指针。
    ///
    /// # Safety
    ///
    /// `ptr` 必须为空指针，或指向可读取且以 NUL 结尾的 C 字符串。
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn request_from_ffi(ptr: *const c_char) -> Report {
        match catch_unwind(AssertUnwindSafe(|| unsafe { request_from_ffi_impl(ptr) })) {
            Ok(report) => report,
            Err(payload) => Report {
                status: 500,
                message: string_to_cstring(&panic_message(payload.as_ref()), false),
            },
        }
    }

    /// 释放由 [`request_from_ffi`] 返回的消息字符串。
    ///
    /// 指针必须为 null，或是此前由 `request_from_ffi` 返回且尚未释放的消息指针。
    ///
    /// # Safety
    ///
    /// 非空指针必须是尚未释放的 `request_from_ffi` 返回值。
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn free_report_message(ptr: *mut c_char) {
        if !ptr.is_null() {
            unsafe { drop(CString::from_raw(ptr)) };
        }
    }
}
