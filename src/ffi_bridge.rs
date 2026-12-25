//! `ffi-dynamic` feature 下的 C ABI 转接层与 panic 防护边界。
//!
//! 只做转接：把 C 侧字符串、指针和结构体转换成 Rust 调用，再把结果转回 C ABI；
//! 不修改 `extern_bindings` 或 `easyuser` 中的任何默认实现。
//!
//! 内存契约：本模块返回的所有字符串都由 Rust 分配，必须交给
//! `free_report_message` 或 `rssust_bridge_free` 释放；C 侧输入只在调用期间借用。
//! 每个导出入口都必须经过 [`guard`]，绝不允许 Rust panic 跨出 `extern "C"` 边界。

use crate::easyuser::{
    date_str_to_rss, now, params_to_hashmap, resolve_url, rfc3339_to_rss, sanitize_xml_text,
    string_to_cstring, strip_script_style, truncate,
};
use crate::extern_bindings::{Report, free_report_message, request_from_ffi};
use rss::{ChannelBuilder, ItemBuilder};
use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// FFI ABI 版本号；宿主应先校验版本再调用其他符号。
pub const ABI_VERSION: u32 = 1;

/// 传给 [`rssust_bridge_build_rss`] 的单条 RSS 条目，所有字段可为 null（按空字符串处理）。
#[repr(C)]
pub struct FfiRssItem {
    pub title: *const c_char,
    pub link: *const c_char,
    pub description: *const c_char,
    pub pub_date: *const c_char,
    pub author: *const c_char,
}

/// 统一捕获当前调用栈内的 Rust unwind panic，并返回约定好的安全值。
///
/// `catch_unwind` 只覆盖 Rust panic（且要求 `-C panic=unwind`）；无法捕获
/// `abort()`、SIGKILL/OOM、C 侧段错误或宿主进程退出。
pub(crate) fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(payload) => {
            tracing::error!(
                "FFI panic caught at boundary: {}",
                panic_message(payload.as_ref())
            );
            fallback
        }
    }
}

/// 将 panic payload 转成可读日志/错误消息。
pub(crate) fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        message.to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic payload".to_string()
    }
}

/// 构造由 Rust 分配、可由 `free_report_message` 释放的 `Report`。
pub(crate) fn report(status: i32, message: &str) -> Report {
    Report {
        status,
        message: string_to_cstring(message, false),
    }
}

/// 把 C 字符串安全复制为 Rust 字符串；null 按空字符串处理，非 UTF-8 采用替换字符。
unsafe fn from_c(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned()
}

/// 把 Rust 字符串转为由 Rust 分配、供 C 侧持有的 C 字符串。
fn to_c(s: &str) -> *mut c_char {
    string_to_cstring(s, false)
}

/// 返回本 FFI ABI 版本号。
#[unsafe(no_mangle)]
pub extern "C" fn rssust_ffi_abi_version() -> u32 {
    guard(0, || ABI_VERSION)
}

/// 分配一块由 Rust 分配的 NUL 结尾缓冲区，供 C 回调写入返回字符串。
///
/// 返回长度为 `len + 1` 且已清零的缓冲区，C 侧最多写入 `len` 个非 NUL 字节；
/// 返回的指针必须交给 [`free_report_message`] / `rssust_bridge_free`，不可使用 C `free`。
/// 分配失败返回 null。
#[unsafe(no_mangle)]
pub extern "C" fn rssust_ffi_alloc(len: usize) -> *mut c_char {
    guard(std::ptr::null_mut(), || {
        // 预填非 NUL 字节，保证 CString 长度为 len 且末尾带 NUL；
        // C 侧可覆盖前 len 字节并写入自己的 NUL 终止符，释放仍走 CString::from_raw。
        match CString::new(vec![b'x'; len]) {
            Ok(value) => value.into_raw(),
            Err(_) => std::ptr::null_mut(),
        }
    })
}

/// 复制一个 C 字符串到 Rust 分配的内存中，供后续交给 `free_report_message` 释放。
///
/// 输入为 null 时返回 null；字符串含内部 NUL 时返回 null。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rssust_ffi_dup(ptr: *const c_char) -> *mut c_char {
    guard(std::ptr::null_mut(), || {
        if ptr.is_null() {
            return std::ptr::null_mut();
        }
        to_c(&unsafe { from_c(ptr) })
    })
}

/// 转发到现有 `request_from_ffi`，额外加一层 panic 边界保护。
///
/// # Safety
///
/// `request` 必须为 null 或指向可读的 NUL 结尾 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rssust_bridge_route(request: *const c_char) -> Report {
    guard(report(500, "Internal Server Error: panic"), || unsafe {
        request_from_ffi(request)
    })
}

/// 转发到现有 `free_report_message`，释放本模块及 `extern_bindings` 返回的字符串。
///
/// # Safety
///
/// `ptr` 必须为 null 或未释放的 Rust 分配 C 字符串指针。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rssust_bridge_free(ptr: *mut c_char) {
    guard((), || unsafe { free_report_message(ptr) });
}

/// 转发 `easyuser::sanitize_xml_text`。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rssust_bridge_sanitize_xml_text(input: *const c_char) -> *mut c_char {
    guard(std::ptr::null_mut(), || {
        let rust = unsafe { from_c(input) };
        to_c(&sanitize_xml_text(&rust))
    })
}

/// 转发 `easyuser::strip_script_style`。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rssust_bridge_strip_script_style(input: *const c_char) -> *mut c_char {
    guard(std::ptr::null_mut(), || {
        let rust = unsafe { from_c(input) };
        to_c(&strip_script_style(&rust))
    })
}

/// 转发 `easyuser::resolve_url`。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rssust_bridge_resolve_url(
    href: *const c_char,
    base: *const c_char,
) -> *mut c_char {
    guard(std::ptr::null_mut(), || {
        to_c(&resolve_url(&unsafe { from_c(href) }, &unsafe {
            from_c(base)
        }))
    })
}

/// 转发 `easyuser::truncate`。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rssust_bridge_truncate(input: *const c_char, n: usize) -> *mut c_char {
    guard(std::ptr::null_mut(), || {
        to_c(&truncate(&unsafe { from_c(input) }, n))
    })
}

/// 转发 `easyuser::now`（RFC 2822 当前时间）。
#[unsafe(no_mangle)]
pub extern "C" fn rssust_bridge_now() -> *mut c_char {
    guard(std::ptr::null_mut(), || to_c(&now()))
}

/// 转发 `easyuser::rfc3339_to_rss`。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rssust_bridge_rfc3339_to_rss(input: *const c_char) -> *mut c_char {
    guard(std::ptr::null_mut(), || {
        to_c(&rfc3339_to_rss(&unsafe { from_c(input) }))
    })
}

/// 转发 `easyuser::date_str_to_rss`；无法解析时返回 null。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rssust_bridge_date_str_to_rss(
    input: *const c_char,
    fmt: *const c_char,
    offset: *const c_char,
) -> *mut c_char {
    guard(std::ptr::null_mut(), || {
        match date_str_to_rss(
            &unsafe { from_c(input) },
            &unsafe { from_c(fmt) },
            &unsafe { from_c(offset) },
        ) {
            Some(value) => to_c(&value),
            None => std::ptr::null_mut(),
        }
    })
}

/// 从原始查询串中读取经过百分号解码的参数值；缺失时返回 null。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rssust_bridge_param_get(
    query: *const c_char,
    key: *const c_char,
) -> *mut c_char {
    guard(std::ptr::null_mut(), || {
        if query.is_null() || key.is_null() {
            return std::ptr::null_mut();
        }
        let params = params_to_hashmap(&unsafe { from_c(query) });
        match params.get(&unsafe { from_c(key) }) {
            Some(value) => to_c(value),
            None => std::ptr::null_mut(),
        }
    })
}

/// 用现有 `rss::ChannelBuilder` / `ItemBuilder` 组装 RSS XML。
///
/// `items` 可为 null（仅当 `len == 0`）；返回 `Report{status: 200}` 时为 RSS XML，
/// 参数非法返回 `400`，panic 返回 `500`。
///
/// # Safety
///
/// `items` 非空时必须指向至少 `len` 个有效的 [`FfiRssItem`]，其中每个指针为 null 或 NUL 结尾字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rssust_bridge_build_rss(
    title: *const c_char,
    link: *const c_char,
    description: *const c_char,
    items: *const FfiRssItem,
    len: usize,
) -> Report {
    guard(report(500, "Internal Server Error: panic"), || {
        if len > 0 && items.is_null() {
            return report(400, "Bad Request: items is null");
        }
        let mut built = Vec::with_capacity(len);
        for i in 0..len {
            let item = unsafe { &*items.add(i) };
            built.push(
                ItemBuilder::default()
                    .title(unsafe { from_c(item.title) })
                    .link(unsafe { from_c(item.link) })
                    .description(unsafe { from_c(item.description) })
                    .pub_date(unsafe { from_c(item.pub_date) })
                    .author(unsafe { from_c(item.author) })
                    .build(),
            );
        }
        let channel = ChannelBuilder::default()
            .title(unsafe { from_c(title) })
            .link(unsafe { from_c(link) })
            .description(unsafe { from_c(description) })
            .items(built)
            .build();
        report(200, &channel.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_catches_rust_panic() {
        let value = guard(-1, || -> i32 { panic!("boom") });
        assert_eq!(value, -1);
        let payload = catch_unwind(|| panic!("boom")).unwrap_err();
        assert_eq!(panic_message(payload.as_ref()), "boom");
    }

    #[test]
    fn bridge_utilities_roundtrip() {
        unsafe {
            let input = CString::new("<a \u{05} & b>").unwrap();
            let sanitized = rssust_bridge_sanitize_xml_text(input.as_ptr());
            assert_eq!(from_c(sanitized), "<a  & b>");
            rssust_bridge_free(sanitized);

            let query = CString::new("limit=3&q=hello%20world").unwrap();
            let key = CString::new("q").unwrap();
            let value = rssust_bridge_param_get(query.as_ptr(), key.as_ptr());
            assert_eq!(from_c(value), "hello world");
            rssust_bridge_free(value);

            let empty = rssust_bridge_param_get(query.as_ptr(), std::ptr::null());
            assert!(empty.is_null());
        }
    }

    #[test]
    fn bridge_build_rss_produces_xml() {
        unsafe {
            let title = CString::new("Demo").unwrap();
            let link = CString::new("https://example.com").unwrap();
            let desc = CString::new("desc").unwrap();
            let item = FfiRssItem {
                title: CString::new("Item").unwrap().into_raw(),
                link: std::ptr::null(),
                description: std::ptr::null(),
                pub_date: std::ptr::null(),
                author: std::ptr::null(),
            };
            let rep =
                rssust_bridge_build_rss(title.as_ptr(), link.as_ptr(), desc.as_ptr(), &item, 1);
            assert_eq!(rep.status, 200);
            let body = from_c(rep.message);
            assert!(body.contains("<title>Item</title>"));
            rssust_bridge_free(rep.message);
            drop(CString::from_raw(item.title as *mut c_char));
        }
    }
}
