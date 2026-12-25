//! `ffi-dynamic` feature 下的可替换钩子层。
//!
//! 设计目标是“解耦 + 易回退”：默认代码只在少数入口加一行 `#[cfg(feature = "ffi-dynamic")]`
//! 调用本模块的辅助函数，钩子的注册、转换、超时、panic 兜底与回退策略全部集中在此。
//! 宿主返回 `HOOK_FALLBACK`（-1）即放弃接管，默认逻辑原样执行。
//!
//! 回调会在 Tokio 的 blocking 线程上执行，以避免阻塞 reactor；宿主回调必须线程安全，
//! 且不得跨 `extern "C"` 边界抛出 C++ 异常或发生段错误（`catch_unwind` 只覆盖 Rust panic）。
//! 回调通过 `*out_message` 交出的字符串必须由 `rssust_ffi_alloc` / `rssust_ffi_dup`
//! 分配，Rust 侧读取后会用 `free_report_message` 释放。

use crate::easyuser::HttpError;
use crate::extern_bindings::free_report_message;
use crate::ffi_bridge::guard;
use anyhow::{Error, anyhow};
use std::collections::HashMap;
use std::ffi::{CString, c_char};
use std::future::Future;
use std::sync::{OnceLock, RwLock};
use tracing::{debug, warn};

/// 本钩子 ABI 版本号。
pub const ABI_VERSION: u32 = 1;

/// 回调返回该值表示放弃接管，回退到 Rssust 默认逻辑。
pub const HOOK_FALLBACK: i32 = -1;

/// 槽位编号：`rssust_hook_clear` 使用。
pub const HOOK_SERVE: u32 = 1;
pub const HOOK_FETCH: u32 = 2;
pub const HOOK_ROUTE: u32 = 3;

/// SERVE 钩子：返回 `0` 表示宿主已自行负责服务，`HOOK_FALLBACK` 表示继续默认监听。
pub type ServeHookFn = unsafe extern "C" fn() -> i32;
/// FETCH 钩子：返回状态码，并通过 `out_message` 交出 Rust 分配的消息指针。
/// `body` 为 null 表示无请求体；`out_message` 不可为 null。
pub type FetchHookFn = unsafe extern "C" fn(
    method: *const c_char,
    url: *const c_char,
    headers_json: *const c_char,
    body: *const c_char,
    out_message: *mut *mut c_char,
) -> i32;
/// ROUTE 钩子：返回状态码，并通过 `out_message` 交出 Rust 分配的消息指针。
/// `query_json` 为查询参数键值对象；`out_message` 不可为 null。
pub type RouteHookFn = unsafe extern "C" fn(
    path: *const c_char,
    query_json: *const c_char,
    out_message: *mut *mut c_char,
) -> i32;

#[derive(Clone, Copy)]
enum HookFn {
    Serve(ServeHookFn),
    Fetch(FetchHookFn),
    Route(RouteHookFn),
}

fn hooks() -> &'static RwLock<HashMap<u32, HookFn>> {
    static HOOKS: OnceLock<RwLock<HashMap<u32, HookFn>>> = OnceLock::new();
    HOOKS.get_or_init(|| RwLock::new(HashMap::new()))
}

fn lock_hooks() -> std::sync::RwLockWriteGuard<'static, HashMap<u32, HookFn>> {
    match hooks().write() {
        Ok(guard) => guard,
        Err(poisoned) => {
            warn!("FFI hook registry lock was poisoned; recovering");
            hooks().clear_poison();
            poisoned.into_inner()
        }
    }
}

fn read_hook(slot: u32) -> Option<HookFn> {
    let map = match hooks().read() {
        Ok(guard) => guard,
        Err(poisoned) => {
            warn!("FFI hook registry lock was poisoned; recovering");
            hooks().clear_poison();
            poisoned.into_inner()
        }
    };
    map.get(&slot).copied()
}

fn set_hook(slot: u32, hook: Option<HookFn>) {
    let mut map = lock_hooks();
    match hook {
        Some(hook) => {
            map.insert(slot, hook);
        }
        None => {
            map.remove(&slot);
        }
    }
}

/// 返回钩子 ABI 版本号。
#[unsafe(no_mangle)]
pub extern "C" fn rssust_hook_abi_version() -> u32 {
    guard(0, || ABI_VERSION)
}

/// 返回“回退”哨兵值，宿主可用它表示不接管。
#[unsafe(no_mangle)]
pub extern "C" fn rssust_hook_fallback() -> i32 {
    guard(HOOK_FALLBACK, || HOOK_FALLBACK)
}

/// 设置/清空 SERVE 钩子；传入 null 即清空。
#[unsafe(no_mangle)]
pub extern "C" fn rssust_hook_set_serve(hook: Option<ServeHookFn>) {
    guard((), || set_hook(HOOK_SERVE, hook.map(HookFn::Serve)));
}

/// 设置/清空 FETCH 钩子；传入 null 即清空。
#[unsafe(no_mangle)]
pub extern "C" fn rssust_hook_set_fetch(hook: Option<FetchHookFn>) {
    guard((), || set_hook(HOOK_FETCH, hook.map(HookFn::Fetch)));
}

/// 设置/清空 ROUTE 钩子；传入 null 即清空。
#[unsafe(no_mangle)]
pub extern "C" fn rssust_hook_set_route(hook: Option<RouteHookFn>) {
    guard((), || set_hook(HOOK_ROUTE, hook.map(HookFn::Route)));
}

/// 清空指定槽位（`HOOK_SERVE` / `HOOK_FETCH` / `HOOK_ROUTE`）；未知槽位忽略。
#[unsafe(no_mangle)]
pub extern "C" fn rssust_hook_clear(slot: u32) {
    guard((), || set_hook(slot, None));
}

/// 清空所有已注册钩子，恢复默认行为。
#[unsafe(no_mangle)]
pub extern "C" fn rssust_hook_clear_all() {
    guard((), || lock_hooks().clear());
}

/// 释放回调返回的 `Report.message`；等价于 `free_report_message`。
///
/// # Safety
///
/// `ptr` 必须为 null 或未释放的 Rust 分配 C 字符串指针。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rssust_hook_free_report_message(ptr: *mut c_char) {
    guard((), || unsafe { free_report_message(ptr) });
}

/// blocking 线程内部使用的可跨线程结果；裸指针绝不跨线程传递。
enum HookOutcome {
    Fallback,
    Value(String),
    Error(i32, String),
}

/// 读取回调返回的状态码与消息指针并立即释放消息，转成可跨线程的 [`HookOutcome`]。
fn take_report(status: i32, message_ptr: *mut c_char) -> HookOutcome {
    let message = guard(String::new(), || {
        if message_ptr.is_null() {
            String::new()
        } else {
            let owned = unsafe { std::ffi::CStr::from_ptr(message_ptr) }
                .to_string_lossy()
                .into_owned();
            unsafe { free_report_message(message_ptr) };
            owned
        }
    });
    if status == HOOK_FALLBACK {
        debug!("FFI hook declined takeover (fallback)");
        HookOutcome::Fallback
    } else if status == 200 {
        HookOutcome::Value(message)
    } else {
        HookOutcome::Error(status, message)
    }
}

fn outcome_to_result(outcome: HookOutcome, http_error: bool) -> Option<Result<String, Error>> {
    match outcome {
        HookOutcome::Fallback => None,
        HookOutcome::Value(value) => Some(Ok(value)),
        HookOutcome::Error(status, message) if http_error => {
            let code = u16::try_from(status).unwrap_or(500);
            Some(Err(HttpError::new(code, message).into()))
        }
        HookOutcome::Error(status, message) => Some(Err(anyhow!(
            "FFI hook returned status {}: {}",
            status,
            message
        ))),
    }
}

/// 将 `headers` 序列化成 JSON 对象；重复键由后出现的值覆盖。
fn headers_json(headers: &[(&str, &str)]) -> String {
    let mut map = serde_json::Map::new();
    for &(k, v) in headers {
        map.insert(k.to_string(), serde_json::Value::String(v.to_string()));
    }
    serde_json::Value::Object(map).to_string()
}

/// 同步执行 SERVE 钩子，返回 `true` 表示宿主已接管服务。
///
/// 不依赖 Tokio runtime，可在任意宿主线程调用。
fn invoke_serve_takeover() -> bool {
    let Some(HookFn::Serve(hook)) = read_hook(HOOK_SERVE) else {
        return false;
    };
    match guard(HOOK_FALLBACK, || unsafe { hook() }) {
        0 => {
            tracing::info!("FFI SERVE hook took over the server loop");
            true
        }
        HOOK_FALLBACK => false,
        other => {
            warn!(
                "FFI SERVE hook returned {}; falling back to default server",
                other
            );
            false
        }
    }
}

/// 在 blocking 线程上运行 SERVE 钩子；返回 `true` 表示宿主已接管服务。
pub async fn serve_takeover() -> bool {
    if !matches!(read_hook(HOOK_SERVE), Some(HookFn::Serve(_))) {
        return false;
    }
    match tokio::task::spawn_blocking(invoke_serve_takeover).await {
        Ok(taken) => taken,
        Err(e) => {
            warn!("FFI SERVE hook task failed: {}; falling back", e);
            false
        }
    }
}

/// 供外部 C 宿主显式触发 SERVE 钩子；返回 `1` 表示已接管，`0` 表示回退默认流程。
///
/// 可在普通宿主线程同步调用（无需 Tokio runtime）；调用后由宿主自行负责监听循环，
/// 或再调用 `request_from_ffi` / `rssust_bridge_route` 处理请求。
#[unsafe(no_mangle)]
pub extern "C" fn rssust_hook_serve_takeover() -> i32 {
    guard(0, || i32::from(invoke_serve_takeover()))
}

/// 调用 FETCH 钩子；未注册或返回 `HOOK_FALLBACK` 时返回 `None`，由调用方走默认逻辑。
pub async fn fetch_if_hooked(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> Option<Result<String, Error>> {
    let Some(HookFn::Fetch(hook)) = read_hook(HOOK_FETCH) else {
        return None;
    };
    let method = method.to_string();
    let url = url.to_string();
    let headers = headers_json(headers);
    let body = body.map(str::to_string);
    let task = tokio::task::spawn_blocking(move || {
        guard(HookOutcome::Fallback, || -> HookOutcome {
            let Ok(m) = CString::new(method) else {
                return HookOutcome::Fallback;
            };
            let Ok(u) = CString::new(url) else {
                return HookOutcome::Fallback;
            };
            let Ok(h) = CString::new(headers) else {
                return HookOutcome::Fallback;
            };
            let b = match &body {
                Some(value) => match CString::new(value.as_str()) {
                    Ok(v) => Some(v),
                    Err(_) => return HookOutcome::Fallback,
                },
                None => None,
            };
            let mut out = std::ptr::null_mut();
            let status = unsafe {
                hook(
                    m.as_ptr(),
                    u.as_ptr(),
                    h.as_ptr(),
                    b.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
                    &mut out,
                )
            };
            take_report(status, out)
        })
    });
    match tokio::time::timeout(crate::config::request_timeout(), task).await {
        Ok(Ok(outcome)) => outcome_to_result(outcome, false),
        Ok(Err(e)) => Some(Err(anyhow!("FFI FETCH hook task failed: {}", e))),
        Err(_) => Some(Err(anyhow!("FFI FETCH hook timed out"))),
    }
}

/// 在缓存作用域内为一次上游抓取套上 FETCH 钩子；未接管时执行 `fallback`。
pub async fn wrap_fetch_hook<F, Fut>(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    fallback: F,
) -> Result<String, Error>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<String, Error>>,
{
    if let Some(hooked) = fetch_if_hooked(method, url, headers, None).await {
        hooked
    } else {
        fallback().await
    }
}

/// 调用 ROUTE 钩子；未注册或返回 `HOOK_FALLBACK` 时返回 `None`。
pub async fn route_if_hooked(
    url: &str,
    params: &HashMap<String, String>,
) -> Option<Result<String, Error>> {
    let Some(HookFn::Route(hook)) = read_hook(HOOK_ROUTE) else {
        return None;
    };
    let path = url.to_string();
    let query = serde_json::Value::Object(
        params
            .iter()
            .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
            .collect(),
    )
    .to_string();
    let task = tokio::task::spawn_blocking(move || {
        guard(HookOutcome::Fallback, || -> HookOutcome {
            let (Ok(p), Ok(q)) = (CString::new(path), CString::new(query)) else {
                return HookOutcome::Fallback;
            };
            let mut out = std::ptr::null_mut();
            let status = unsafe { hook(p.as_ptr(), q.as_ptr(), &mut out) };
            take_report(status, out)
        })
    });
    match tokio::time::timeout(crate::config::request_timeout(), task).await {
        Ok(Ok(outcome)) => outcome_to_result(outcome, true),
        Ok(Err(e)) => Some(Err(anyhow!("FFI ROUTE hook task failed: {}", e))),
        Err(_) => Some(Err(anyhow!("FFI ROUTE hook timed out"))),
    }
}

/// 与 `request_rules` 一致的收尾：记录统计，失败时清理本次缓存作用域。
pub fn record_route_result(url: &str, result: Result<String, Error>) -> Result<String, Error> {
    match &result {
        Ok(_) => {
            debug!("Route {} generated successfully", url);
            crate::stats::record_request(url.to_string());
        }
        Err(e) => {
            warn!("Route {} generation failed: {}", url, e);
            crate::rate_limit::cleanup_on_error();
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi_bridge::rssust_ffi_dup;
    use std::ffi::c_void;

    unsafe fn str_from(ptr: *const c_char) -> String {
        unsafe { std::ffi::CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }

    unsafe extern "C" fn serve_ok() -> i32 {
        0
    }

    unsafe extern "C" fn serve_fallback() -> i32 {
        HOOK_FALLBACK
    }

    unsafe extern "C" fn fallback_route(
        _path: *const c_char,
        _query: *const c_char,
        _out: *mut *mut c_char,
    ) -> i32 {
        HOOK_FALLBACK
    }

    unsafe extern "C" fn custom_route(
        path: *const c_char,
        query: *const c_char,
        out: *mut *mut c_char,
    ) -> i32 {
        let p = unsafe { str_from(path) };
        let q = unsafe { str_from(query) };
        let body = format!("path={p}&query={q}");
        unsafe {
            *out = rssust_ffi_dup(CString::new(body).unwrap().as_ptr());
        }
        200
    }

    unsafe extern "C" fn custom_fetch(
        _method: *const c_char,
        url: *const c_char,
        _headers: *const c_char,
        body: *const c_char,
        out: *mut *mut c_char,
    ) -> i32 {
        let body_text = if body.is_null() {
            String::new()
        } else {
            unsafe { str_from(body) }
        };
        let text = format!("fetched:{}:{}", unsafe { str_from(url) }, body_text);
        unsafe {
            *out = rssust_ffi_dup(CString::new(text).unwrap().as_ptr());
        }
        200
    }

    unsafe extern "C" fn error_hook() -> i32 {
        42
    }

    fn clear() {
        rssust_hook_clear_all();
    }

    #[tokio::test]
    async fn route_hook_takeover_and_fallback() {
        clear();
        assert!(route_if_hooked("/x", &HashMap::new()).await.is_none());

        rssust_hook_set_route(Some(custom_route));
        let mut params = HashMap::new();
        params.insert("limit".to_string(), "2".to_string());
        let res = route_if_hooked("/hooked", &params).await.unwrap().unwrap();
        assert_eq!(res, "path=/hooked&query={\"limit\":\"2\"}");

        rssust_hook_set_route(Some(fallback_route));
        assert!(route_if_hooked("/hooked", &params).await.is_none());

        rssust_hook_set_route(None);
        assert!(route_if_hooked("/hooked", &params).await.is_none());
    }

    #[tokio::test]
    async fn fetch_hook_takeover_and_fallback() {
        clear();
        rssust_hook_set_fetch(Some(custom_fetch));
        let res = fetch_if_hooked("POST", "https://example.com", &[("X-A", "1")], Some("body"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(res, "fetched:https://example.com:body");

        let _: Option<unsafe extern "C" fn() -> i32> =
            Some(error_hook as unsafe extern "C" fn() -> i32);
        rssust_hook_clear(HOOK_FETCH);
        assert!(
            fetch_if_hooked("GET", "https://example.com", &[], None)
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn serve_hook_takeover_and_nonzero_fallback() {
        clear();
        assert!(!serve_takeover().await);
        rssust_hook_set_serve(Some(serve_ok));
        assert!(serve_takeover().await);
        rssust_hook_set_serve(Some(serve_fallback));
        assert!(!serve_takeover().await);
        rssust_hook_set_serve(Some(error_hook));
        assert!(!serve_takeover().await);
        clear();
    }

    #[test]
    fn guard_fallback_on_panic() {
        let value: Option<*mut c_void> = guard(None, || -> Option<*mut c_void> {
            panic!("panic in hook helper")
        });
        assert!(value.is_none());
    }
}
