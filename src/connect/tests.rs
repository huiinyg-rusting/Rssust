use super::*;

/// 验证请求目标会拆分路径，并按现有规则解析查询参数。
#[test]
fn parse_request_target_splits_path_and_query() {
    let (path, params) = crate::easyuser::parse_request_target("/feed?name=hello%20world&flag");

    assert_eq!(path, "/feed");
    assert_eq!(params.get("name").map(String::as_str), Some("hello world"));
    assert_eq!(params.get("flag").map(String::as_str), Some(""));
}

/// 验证不同响应类型保留各自的 Content-Type 和响应体。
#[test]
fn render_preserves_response_content_types_and_bodies() {
    let responses = [
        (
            ShowToUser::Html {
                res: Ok("html".to_string()),
            },
            "text/html; charset=utf-8",
            b"html".as_slice(),
        ),
        (
            ShowToUser::Json {
                res: Ok("{}".to_string()),
            },
            "application/json; charset=utf-8",
            b"{}".as_slice(),
        ),
        (
            ShowToUser::Rss {
                res: Ok("<rss/>".to_string()),
            },
            "application/xml; charset=utf-8",
            b"<rss/>".as_slice(),
        ),
        (
            ShowToUser::File {
                res: Ok(vec![0, 1, 2]),
                content_type: "application/octet-stream".to_string(),
            },
            "application/octet-stream",
            b"\0\x01\x02".as_slice(),
        ),
    ];

    for (response, expected_content_type, expected_body) in responses {
        let (status, content_type, body) = render(response);

        assert_eq!(status, 200);
        assert_eq!(content_type, expected_content_type);
        assert_eq!(body, expected_body);
    }
}

/// 验证 HTTP 错误的状态码和消息会传递到渲染结果。
#[test]
fn render_preserves_http_error_status_and_message() {
    let response = ShowToUser::Json {
        res: Err(HttpError::not_found("missing").into()),
    };

    let (status, content_type, body) = render(response);

    assert_eq!(status, 404);
    assert_eq!(content_type, "text/plain; charset=utf-8");
    assert_eq!(body, b"missing");
}

/// 验证请求行解析、HTTP/1.1 默认版本及无效请求行处理。
#[test]
fn parse_request_line_handles_optional_version_and_invalid_lines() {
    assert_eq!(
        parse_request_line("GET /docs/index.html HTTP/1.0\r\nHost: localhost"),
        Some(("GET", "/docs/index.html", "HTTP/1.0"))
    );
    assert_eq!(
        parse_request_line("HEAD /favicon.ico"),
        Some(("HEAD", "/favicon.ico", "HTTP/1.1"))
    );
    assert_eq!(parse_request_line("GET"), None);
    assert_eq!(parse_request_line(""), None);
}

/// 验证 HTTP/1.0 和 HTTP/1.1 的连接保持规则及 token 解析。
#[test]
fn parse_keep_alive_obeys_http_versions_and_connection_tokens() {
    let cases = [
        ("GET / HTTP/1.1\r\nHost: localhost\r\n", "HTTP/1.1", true),
        ("GET / HTTP/1.1\r\nConnection: close\r\n", "HTTP/1.1", false),
        (
            "GET / HTTP/1.1\r\ncOnNeCtIoN: keep-alive, CLOSE\r\n",
            "HTTP/1.1",
            false,
        ),
        ("GET / HTTP/1.0\r\n", "HTTP/1.0", false),
        (
            "GET / HTTP/1.0\r\nConnection: Keep-Alive\r\n",
            "HTTP/1.0",
            true,
        ),
        (
            "GET / HTTP/1.0\r\nConnection: keep-alive, close\r\n",
            "HTTP/1.0",
            false,
        ),
    ];

    for (head, version, expected) in cases {
        assert_eq!(parse_keep_alive(head, version), expected, "{head:?}");
    }
}

/// 验证静态资源扩展名映射到预期 MIME 类型。
#[test]
fn mime_type_maps_static_file_extensions() {
    let cases = [
        ("/assets/site.css", "text/css; charset=utf-8"),
        ("/assets/app.js", "application/javascript; charset=utf-8"),
        ("/assets/logo.svg", "image/svg+xml"),
        ("/assets/logo.png", "image/png"),
        ("/assets/photo.jpg", "image/jpeg"),
        ("/assets/photo.jpeg", "image/jpeg"),
        ("/assets/animation.gif", "image/gif"),
        ("/favicon.ico", "image/x-icon"),
        ("/assets/font.woff2", "font/woff2"),
        ("/assets/font.woff", "font/woff"),
        ("/assets/font.ttf", "font/ttf"),
        ("/assets/data.json", "application/json; charset=utf-8"),
        ("/assets/feed.xml", "application/xml; charset=utf-8"),
        ("/docs/index.html", "text/html; charset=utf-8"),
    ];

    for (path, expected) in cases {
        assert_eq!(mime_type(path), expected, "{path}");
    }
}
