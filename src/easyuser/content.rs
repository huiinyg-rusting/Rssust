use regex::Regex;
use std::sync::LazyLock;

static SCRIPT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<script.*?</script>").expect("固定 script 正则无效"));
static STYLE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<style.*?</style>").expect("固定 style 正则无效"));

/// 按名称读取环境变量；变量不存在或无法读取时返回 `None`。
pub fn env_search(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// 去除字符串两端连续的双引号。
pub fn no_double_quotes(s: String) -> String {
    s.trim_matches('"').to_string()
}

/// 从 HTML 文本中移除 `<script>` 和 `<style>` 块。
pub fn strip_script_style(html: &str) -> String {
    STYLE_RE
        .replace_all(&SCRIPT_RE.replace_all(html, ""), "")
        .into_owned()
}
/// 截断字符串到最多 `n` 个 Unicode 字符，并在省略内容时追加省略号。
pub fn truncate(s: &str, n: usize) -> String {
    let mut cs = s.chars();
    let mut out: String = cs.by_ref().take(n).collect();
    if cs.next().is_some() {
        out.push('…');
    }
    out
}

/// 转义 HTML 文本中的特殊字符，避免上游内容破坏 RSS 的 `<description>` XML 结构。
pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// 过滤 XML 1.0 不允许的字符（如上游正文偶发的 \x05 / \x1E 控制字符），避免 RSS 变成非法 XML
pub fn sanitize_xml_text(s: &str) -> String {
    s.chars()
        .filter(|c| {
            matches!(c, '\t' | '\n' | '\r')
                || ('\u{20}'..='\u{D7FF}').contains(c)
                || ('\u{E000}'..='\u{FFFD}').contains(c)
                || ('\u{10000}'..='\u{10FFFF}').contains(c)
        })
        .collect()
}

/// 将相对或绝对链接解析为基于给定基础 URL 的绝对 URL。
pub fn resolve_url(href: &str, base: &str) -> String {
    if href.starts_with("//") {
        let scheme = base.split_once("://").map_or("https", |(scheme, _)| scheme);
        return format!("{scheme}:{href}");
    }

    if href
        .split_once(':')
        .is_some_and(|(scheme, _)| !scheme.is_empty() && !scheme.contains('/'))
    {
        return href.to_string();
    }

    let Some((scheme, rest)) = base.split_once("://") else {
        return href.to_string();
    };
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let (host, base_path) = match rest.split_once('/') {
        Some((host, path)) => (host, path),
        None => (rest, ""),
    };

    let suffix_start = href.find(['?', '#']).unwrap_or(href.len());
    let (href_path, suffix) = href.split_at(suffix_start);
    let mut segments: Vec<&str> = if href_path.starts_with('/') {
        Vec::new()
    } else if href_path.is_empty() {
        base_path
            .split('/')
            .filter(|segment| !segment.is_empty())
            .collect()
    } else {
        let mut segments: Vec<&str> = base_path
            .split('/')
            .filter(|segment| !segment.is_empty())
            .collect();
        if !base_path.ends_with('/') {
            segments.pop();
        }
        segments
    };

    for segment in href_path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }

    format!("{scheme}://{host}/{}{suffix}", segments.join("/"))
}
