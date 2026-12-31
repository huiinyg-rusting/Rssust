//! 路由共用工具的兼容门面。
//!
//! 实现按职责拆分到子模块，原有 `easyuser::函数名` 路径通过重导出保持兼容。

pub mod content;
pub mod cookies;
pub mod datetime;
pub mod error;
pub mod ffi;
pub mod http;
pub mod params;

pub use content::{
    env_search, escape_html, no_double_quotes, resolve_url, sanitize_xml_text, strip_script_style,
    truncate,
};
pub use cookies::{CookieFilter, cookie_header_for_url, load_cookie_header_for_url};
pub use datetime::{
    chinese_date_to_parse, date_str_to_rss, datetime_str_to_rss, now, rfc2822_to_rss,
    rfc3339_to_rss, rfc3339_to_rss_utc, timestamp_to_rss, utc_str_to_rss,
};
pub use error::HttpError;
pub use ffi::{cstring_to_string, string_to_cstring};
pub use http::{
    UA_CHROME, client_with_cookie, fetch_browser_get, fetch_browser_get_with_headers,
    fetch_browser_get_with_headers_profile, fetch_browser_get_with_profile, fetch_reqwest_get,
    fetch_reqwest_get_with_headers, fetch_reqwest_get_with_retry, fetch_reqwest_post,
    fetch_reqwest_post_json, fetch_reqwest_post_json_with_headers, observed_origins,
};
pub(crate) use params::parse_request_target;

#[cfg(test)]
mod tests;
pub use params::{
    hashmap_to_params, opt_usize, params_to_hashmap, parse_bool, req_optional, req_param, req_usize,
};
