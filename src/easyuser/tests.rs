use super::{content, datetime, ffi, params};
use std::collections::HashMap;
use std::ffi::CString;

#[test]
fn escapes_html_special_characters() {
    assert_eq!(
        content::escape_html("<a href=\"x\">a&b'c</a>"),
        "&lt;a href=&quot;x&quot;&gt;a&amp;b&#39;c&lt;/a&gt;"
    );
}

#[test]
fn truncates_by_unicode_characters() {
    assert_eq!(content::truncate("你好世界", 2), "你好…");
    assert_eq!(content::truncate("你好", 2), "你好");
}

#[test]
fn strips_script_and_style_blocks() {
    assert_eq!(
        content::strip_script_style("<p>ok</p><script>x()</script><style>.x{}</style>"),
        "<p>ok</p>"
    );
}

#[test]
fn resolves_relative_and_parent_urls() {
    assert_eq!(
        content::resolve_url("../item", "https://example.com/news/latest"),
        "https://example.com/item"
    );
}

#[test]
fn resolves_root_and_protocol_relative_urls() {
    assert_eq!(
        content::resolve_url("/article", "https://example.com/news/latest"),
        "https://example.com/article"
    );
    assert_eq!(
        content::resolve_url("//cdn.example.com/image.png", "https://example.com/"),
        "https://cdn.example.com/image.png"
    );
}

#[test]
fn resolves_relative_paths_and_query_only_references() {
    assert_eq!(
        content::resolve_url("article", "https://example.com/news/latest"),
        "https://example.com/news/article"
    );
    assert_eq!(
        content::resolve_url("?page=2#top", "https://example.com/news/latest"),
        "https://example.com/news/latest?page=2#top"
    );
    assert_eq!(
        content::resolve_url("article", "https://example.com/news/latest?old=1"),
        "https://example.com/news/article"
    );
}

#[test]
fn rejects_invalid_chinese_dates() {
    assert!(datetime::chinese_date_to_parse("13月40日").is_none());
    assert!(datetime::chinese_date_to_parse("无日期").is_none());
}

#[test]
fn rejects_malformed_datetime_strings() {
    assert!(datetime::datetime_str_to_rss("not-a-date").is_none());
    assert!(datetime::utc_str_to_rss("not-a-date").is_none());
}

#[test]
fn parses_query_values_and_flags() {
    let parsed = params::params_to_hashmap("name=hello%20world&flag&empty=&name=last");
    assert_eq!(parsed.get("name").map(String::as_str), Some("last"));
    assert_eq!(parsed.get("flag").map(String::as_str), Some(""));
    assert_eq!(parsed.get("empty").map(String::as_str), Some(""));
}

#[test]
fn request_target_without_query_has_empty_parameters() {
    assert_eq!(
        params::parse_request_target("/feed"),
        ("/feed".into(), HashMap::new())
    );
}

#[test]
fn malformed_percent_encoding_is_preserved() {
    assert_eq!(
        params::params_to_hashmap("value=%GG")
            .get("value")
            .map(String::as_str),
        Some("%GG")
    );
}

#[test]
fn cstring_round_trip_and_null_pointer() {
    let ptr = ffi::string_to_cstring("中文", true);
    assert!(!ptr.is_null());
    assert_eq!(unsafe { ffi::cstring_to_string(ptr) }, "中文");
    unsafe { drop(CString::from_raw(ptr)) };
    assert_eq!(unsafe { ffi::cstring_to_string(std::ptr::null_mut()) }, "");
}

#[test]
fn rejects_interior_nul() {
    assert!(ffi::string_to_cstring("a\0b", true).is_null());
}
