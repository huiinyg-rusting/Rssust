pub mod cli;
pub mod config;
#[cfg(feature = "cookie")]
pub mod cookies;
#[cfg(feature = "docs")]
pub mod doc;
pub mod easyuser;
pub mod logger;
pub mod rate_limit;
pub mod request_rules;
pub mod router;
#[cfg(feature = "scripts")]
pub mod scripts;
pub mod stats;

pub mod connect {
    use crate::easyuser::HttpError;
    use crate::request_rules::*;
    use anyhow::{Context, Error, anyhow};
    use std::collections::HashMap;
    use std::env;
    use std::path::Path;
    use std::sync::OnceLock;
    use std::time::Duration;
    use tokio::fs;
    use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
    use tokio::sync::Semaphore;
    use tracing::{debug, info, warn};

    const MAX_HEAD_SIZE: usize = 16 * 1024;
    const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

    /* 并发信号量：许可数 = config.max_concurrent（默认 CPU 核数 ×2），
    每个请求 acquire 一个许可排队执行（FIFO，不拒绝） */
    fn semaphore() -> &'static Semaphore {
        static SEM: OnceLock<Semaphore> = OnceLock::new();
        SEM.get_or_init(|| {
            let permits = crate::config::max_concurrent() as usize;
            info!("Concurrency limit: {} permits", permits);
            Semaphore::new(permits)
        })
    }

    /* 每个连接的处理循环（TCP 或 AF_UNIX 均可）：读请求头 → 解析 URL/参数 → 限流 → 分发(root_rules) → 渲染 → 写回。
    keep-alive 时循环处理同一连接上的下一个请求 */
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
            let head_bytes = buf[..head_len].to_vec();
            let head_str = match std::str::from_utf8(&head_bytes) {
                Ok(s) => s,
                Err(_) => {
                    warn!("Request head is not valid UTF-8");
                    if let Err(e) = write_response(
                        &mut stream,
                        400,
                        "text/plain; charset=utf-8",
                        b"Bad Request",
                        false,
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
                )
                .await
                {
                    warn!("Failed to write response: {}", e);
                }
                return;
            }
            let version = version.to_string();

            let (path, params) = if let Some((before, after)) = target.split_once('?') {
                (
                    before.to_string(),
                    crate::easyuser::params_to_hashmap(after),
                )
            } else {
                (target.to_string(), HashMap::new())
            };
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

            //路由（async）+ 渲染在 tokio worker 线程执行，信号量限流并发数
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

            if let Err(e) =
                write_response(&mut stream, status, &content_type, &body, keep_alive).await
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

    fn parse_request_line(head: &str) -> Option<(&str, &str, &str)> {
        let mut parts = head.lines().next()?.split_whitespace();
        let method = parts.next()?;
        let target = parts.next()?;
        let version = parts.next().unwrap_or("HTTP/1.1");
        Some((method, target, version))
    }

    ///读取完整请求头（到 `\r\n\r\n`）。返回 `Ok(None)` 表示对端干净关闭，`Ok(Some(len))` 为完整头部长度。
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

    fn find_head_end(buf: &[u8]) -> Option<usize> {
        buf.windows(4).position(|w| w == b"\r\n\r\n")
    }

    ///解析 Connection 头判断是否保持连接。
    ///HTTP/1.1 默认 keep-alive，除非显式 `Connection: close`；HTTP/1.0 需要显式 `Connection: keep-alive`。
    fn parse_keep_alive(head: &str, version: &str) -> bool {
        let mut close = false;
        let mut keep = false;
        for line in head.lines() {
            let (key, value) = match line.split_once(':') {
                Some((k, v)) => (k.trim().to_ascii_lowercase(), v.trim().to_ascii_lowercase()),
                None => continue,
            };
            if key == "connection" {
                close |= value == "close";
                keep |= value == "keep-alive";
            }
        }
        if version.starts_with("HTTP/1.1") {
            !close
        } else {
            keep
        }
    }

    ///渲染：将 `ShowToUser` 转为 (状态码, Content-Type, 响应体)。
    ///错误兜底：命中 `HttpError` 则用其自定义状态码与正文，否则默认 500。
    fn render(response: ShowToUser) -> (u16, String, Vec<u8>) {
        match response {
            ShowToUser::Html { res } => match res {
                std::result::Result::Ok(i) => {
                    debug!("Returning HTML, length {}", i.len());
                    (200, "text/html; charset=utf-8".to_string(), i.into_bytes())
                }
                Err(e) => error_render(e),
            },
            ShowToUser::Json { res } => match res {
                std::result::Result::Ok(i) => {
                    debug!("Returning JSON, length {}", i.len());
                    (
                        200,
                        "application/json; charset=utf-8".to_string(),
                        i.into_bytes(),
                    )
                }
                Err(e) => error_render(e),
            },
            ShowToUser::Rss { res } => match res {
                std::result::Result::Ok(i) => {
                    debug!("Returning RSS, length {}", i.len());
                    (
                        200,
                        "application/xml; charset=utf-8".to_string(),
                        i.into_bytes(),
                    )
                }
                Err(e) => error_render(e),
            },
            ShowToUser::File { res, content_type } => match res {
                std::result::Result::Ok(i) => {
                    debug!("Returning file ({}), length {}", content_type, i.len());
                    (200, content_type, i)
                }
                Err(e) => error_render(e),
            },
        }
    }

    ///错误渲染兜底：anyhow 错误中若能挖出 `HttpError` 则用其状态码+正文；`404NotFound` 视为 404；否则默认 500。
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

    async fn write_response<S>(
        stream: &mut S,
        status: u16,
        content_type: &str,
        body: &[u8],
        keep_alive: bool,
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
        stream.write_all(body).await?;
        stream.flush().await
    }

    ///将请求的相对路径安全地拼到 exe 目录下，拒绝 `..`/`.` 段等目录穿越。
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

    pub async fn show_index_doc() -> Result<String, Error> {
        let exe_path = env::current_exe()?;
        let exe_dir = exe_path
            .parent()
            .ok_or_else(|| anyhow!("Could not get executable directory"))?;

        match fs::read_to_string(&Path::new(&exe_dir.join("index/index.html"))).await {
            Ok(i) => Ok(i),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(Error::from(HttpError::not_found("index.html not found")))
            }
            Err(e) => Err(anyhow!("{}:{}", "index.html", e.kind())),
        }
    }
    pub async fn show_doc(path: &str) -> Result<String, Error> {
        let exe_path = env::current_exe()?;

        let exe_dir = exe_path
            .parent()
            .ok_or_else(|| anyhow!("Could not get executable directory"))?;

        let Some(raw) = safe_join(exe_dir, path) else {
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

    async fn read_file_bytes(path: &str) -> Result<Vec<u8>, Error> {
        let exe_path = env::current_exe()?;
        let exe_dir = exe_path
            .parent()
            .ok_or_else(|| anyhow!("Could not get executable directory"))?;

        let raw = safe_join(exe_dir, path)
            .ok_or_else(|| Error::from(HttpError::not_found("404NotFound")))?;
        fs::read(raw)
            .await
            .map_err(|e| anyhow!("{}:{}", path, e.kind()))
    }

    pub fn mime_type(path: &str) -> &'static str {
        if path.ends_with(".css") {
            "text/css; charset=utf-8"
        } else if path.ends_with(".js") {
            "application/javascript; charset=utf-8"
        } else if path.ends_with(".svg") {
            "image/svg+xml"
        } else if path.ends_with(".png") {
            "image/png"
        } else if path.ends_with(".jpg") || path.ends_with(".jpeg") {
            "image/jpeg"
        } else if path.ends_with(".gif") {
            "image/gif"
        } else if path.ends_with(".ico") {
            "image/x-icon"
        } else if path.ends_with(".woff2") {
            "font/woff2"
        } else if path.ends_with(".woff") {
            "font/woff"
        } else if path.ends_with(".ttf") {
            "font/ttf"
        } else if path.ends_with(".json") {
            "application/json; charset=utf-8"
        } else if path.ends_with(".xml") {
            "application/xml; charset=utf-8"
        } else {
            "text/html; charset=utf-8"
        }
    }

    /* 静态文件服务：/favicon.ico、/docs/ 文档页、/index/ 首页资源。
    HTML 走 show_doc，其余按 mime_type 返回二进制 */
    pub async fn serve_static(path: &str) -> crate::request_rules::ShowToUser {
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
}

pub mod extern_bindings {
    use crate::{
        easyuser::{HttpError, cstring_to_string, string_to_cstring},
        request_rules,
    };
    use std::collections::HashMap;
    use std::ffi::{CString, c_char};
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::OnceLock;
    use tokio::runtime::Runtime;

    #[repr(C)]
    pub struct Report {
        pub status: i32,
        pub message: *mut c_char,
    }

    fn ffi_runtime() -> &'static Runtime {
        static RUNTIME: OnceLock<Runtime> = OnceLock::new();
        RUNTIME.get_or_init(|| Runtime::new().expect("failed to create FFI Tokio runtime"))
    }

    fn request_from_ffi_impl(ptr: *const c_char) -> Report {
        let get_link = cstring_to_string(ptr);
        let (path, params) = if let Some((before, after)) = get_link.split_once('?') {
            (
                before.to_string(),
                crate::easyuser::params_to_hashmap(after),
            )
        } else {
            (get_link.to_string(), HashMap::new())
        };
        let result = ffi_runtime().block_on(request_rules::request_rules(&path, params));
        match result {
            Ok(result) => Report {
                status: 200,
                message: string_to_cstring(&result, false),
            },
            Err(e) => Report {
                status: e
                    .downcast_ref::<HttpError>()
                    .map_or(500, |http_error| http_error.status as i32),
                message: string_to_cstring(
                    &e.downcast_ref::<HttpError>().map_or_else(
                        || format!("Internal Server Error: {}", e),
                        |http_error| http_error.message.clone(),
                    ),
                    false,
                ),
            },
        }
    }

    fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
        if let Some(message) = payload.downcast_ref::<&str>() {
            format!("Internal Server Error: panic: {}", message)
        } else if let Some(message) = payload.downcast_ref::<String>() {
            format!("Internal Server Error: panic: {}", message)
        } else {
            "Internal Server Error: panic".to_string()
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn request_from_ffi(ptr: *const c_char) -> Report {
        match catch_unwind(AssertUnwindSafe(|| request_from_ffi_impl(ptr))) {
            Ok(report) => report,
            Err(payload) => Report {
                status: 500,
                message: string_to_cstring(&panic_message(payload.as_ref()), false),
            },
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn free_report_message(ptr: *mut c_char) {
        if !ptr.is_null() {
            unsafe { drop(CString::from_raw(ptr)) };
        }
    }
}
