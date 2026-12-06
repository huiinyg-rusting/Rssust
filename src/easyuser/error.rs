/// 可映射到 HTTP 响应的错误状态码和消息。
#[derive(Debug)]
pub struct HttpError {
    /// HTTP 状态码。
    pub status: u16,
    /// 返回给请求方的错误消息。
    pub message: String,
}

impl std::fmt::Display for HttpError {
    /// 将错误格式化为包含状态码的文本。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HTTP {}: {}", self.status, self.message)
    }
}

impl std::error::Error for HttpError {}

impl HttpError {
    /// 创建指定状态码和消息的 HTTP 错误。
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        HttpError {
            status,
            message: message.into(),
        }
    }

    /// 创建状态码为 400 的错误。
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(400, message)
    }

    /// 创建状态码为 404 的错误。
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(404, message)
    }

    /// 创建状态码为 502 的错误。
    pub fn bad_gateway(message: impl Into<String>) -> Self {
        Self::new(502, message)
    }
}
