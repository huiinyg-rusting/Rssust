use anyhow::{Error, anyhow};
use std::collections::HashMap;

/// 将查询字符串解析为参数映射，并对参数值执行百分号解码。
///
/// 没有 `=` 的非空参数会以空字符串作为值；重复键由后出现的值覆盖。
pub fn params_to_hashmap(query: &str) -> HashMap<String, String> {
    let mut params = HashMap::new();

    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=') {
            let value = urlencoding::decode(value)
                .map(|c| c.into_owned())
                .unwrap_or_else(|_| value.to_string());
            params.insert(key.to_string(), value);
        } else if !pair.is_empty() {
            // 处理没有等号的参数（如 "flag"），值设为空字符串
            params.insert(pair.to_string(), String::new());
        }
    }
    params
}

/// 将请求目标拆分为路径和查询参数。
///
/// 查询参数由 [`params_to_hashmap`] 解析；没有查询字符串时返回空参数映射。
pub(crate) fn parse_request_target(target: &str) -> (String, HashMap<String, String>) {
    match target.split_once('?') {
        Some((path, query)) => (path.to_string(), params_to_hashmap(query)),
        None => (target.to_string(), HashMap::new()),
    }
}

/// 读取非空必需参数；缺失或为空时返回带参数描述的错误。
pub fn req_param(params: &HashMap<String, String>, key: &str, desc: &str) -> Result<String, Error> {
    params
        .get(key)
        .cloned()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Params should contain {} ({})", key, desc))
}

/// 读取可选参数并克隆其值。
pub fn req_optional(params: &HashMap<String, String>, key: &str) -> Option<String> {
    params.get(key).cloned()
}

/// 读取并解析无符号整数参数，缺失、为空或格式不合法时返回错误。
pub fn req_usize(params: &HashMap<String, String>, key: &str, desc: &str) -> Result<usize, Error> {
    let raw = req_param(params, key, desc)?;
    raw.parse::<usize>().map_err(|_| {
        anyhow!(
            "Param {} must be a positive integer ({}), got \"{}\"",
            key,
            desc,
            raw
        )
    })
}

/// 读取可选无符号整数；参数缺失或无法解析时返回默认值。
pub fn opt_usize(params: &HashMap<String, String>, key: &str, default: usize) -> usize {
    params
        .get(key)
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(default)
}

/// 将参数映射序列化为 `key=value` 形式的查询字符串。
///
/// 结果顺序由输入哈希映射的迭代顺序决定，参数不会进行 URL 编码。
pub fn hashmap_to_params(hashmap: HashMap<String, String>) -> String {
    let mut response: String = String::new();
    for (key, value) in hashmap.iter() {
        if !response.is_empty() {
            response.push('&');
        }
        response.push_str(key);
        response.push('=');
        response.push_str(value);
    }
    response
}
/// 将可选字符串解析为布尔值；无法识别时返回指定默认值。
pub fn parse_bool(value: Option<&String>, default: bool) -> bool {
    match value.map(String::as_str) {
        Some("1") | Some("true") | Some("True") => true,
        Some("0") | Some("false") | Some("False") => false,
        Some(other) => other.parse().unwrap_or(default),
        None => default,
    }
}
