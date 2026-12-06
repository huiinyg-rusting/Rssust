use std::ffi::{CStr, CString, c_char};

/// 将 Rust 字符串复制为 C 字符串并将分配所有权交给调用方。
///
/// 字符串包含内部 NUL 字节时返回空指针；空字符串且不允许为空时返回错误文本。
pub fn string_to_cstring(s: &str, allow_empty: bool) -> *mut c_char {
    if !allow_empty && s.is_empty() {
        return c"Internal Server Error".to_owned().into_raw();
    }
    match CString::new(s) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// 将 NUL 结尾 C 字符串复制为 Rust 字符串；空指针转换为空字符串。
///
/// # Safety
///
/// `ptr` 必须为空指针，或指向可读取且以 NUL 结尾的 C 字符串。
pub unsafe fn cstring_to_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned()
}
