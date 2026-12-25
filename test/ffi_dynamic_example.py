#!/usr/bin/env python3
"""ffi-dynamic feature 的 C ABI 端到端示例/回归测试（仅标准库）。

先构建带 feature 的动态库：
    cargo build --lib --features ffi-dynamic

再运行：
    python3 test/ffi_dynamic_example.py --lib target/debug/librssust.so

演示内容：
- catch_unwind 边界与工具函数转接（rssust_bridge_*）
- ROUTE 钩子接管 / 回退 / 错误映射（HOOK_FALLBACK = -1）
- SERVE 钩子接管 / 回退（rssust_hook_serve_takeover）
- FETCH 钩子替换爬虫上游（离线返回假 crates.io 响应，无需外网）
"""

import argparse
import ctypes
import json
import sys
from pathlib import Path


class Report(ctypes.Structure):
    _fields_ = [("status", ctypes.c_int32), ("message", ctypes.c_void_p)]


class FfiRssItem(ctypes.Structure):
    _fields_ = [
        ("title", ctypes.c_char_p),
        ("link", ctypes.c_char_p),
        ("description", ctypes.c_char_p),
        ("pub_date", ctypes.c_char_p),
        ("author", ctypes.c_char_p),
    ]


HOOK_FALLBACK = -1
HOOK_SERVE = 1
HOOK_FETCH = 2
HOOK_ROUTE = 3

# 钩子回调返回 int32 状态码，并通过 out_message 交出 Rust 分配的字符串指针
SERVE_CB = ctypes.CFUNCTYPE(ctypes.c_int32)
ROUTE_CB = ctypes.CFUNCTYPE(ctypes.c_int32, ctypes.c_char_p, ctypes.c_char_p, ctypes.POINTER(ctypes.c_void_p))
FETCH_CB = ctypes.CFUNCTYPE(
    ctypes.c_int32,
    ctypes.c_char_p,
    ctypes.c_char_p,
    ctypes.c_char_p,
    ctypes.c_char_p,
    ctypes.POINTER(ctypes.c_void_p),
)


def bind(lib):
    lib.rssust_ffi_abi_version.restype = ctypes.c_uint32
    lib.rssust_ffi_alloc.argtypes = [ctypes.c_size_t]
    lib.rssust_ffi_alloc.restype = ctypes.c_void_p
    lib.rssust_ffi_dup.argtypes = [ctypes.c_char_p]
    lib.rssust_ffi_dup.restype = ctypes.c_void_p
    lib.rssust_hook_abi_version.restype = ctypes.c_uint32
    lib.rssust_hook_fallback.restype = ctypes.c_int32
    lib.rssust_hook_serve_takeover.argtypes = []
    lib.rssust_hook_serve_takeover.restype = ctypes.c_int32
    lib.rssust_hook_set_serve.argtypes = [ctypes.c_void_p]
    lib.rssust_hook_set_fetch.argtypes = [ctypes.c_void_p]
    lib.rssust_hook_set_route.argtypes = [ctypes.c_void_p]
    lib.rssust_hook_free_report_message.argtypes = [ctypes.c_void_p]
    lib.rssust_hook_clear.argtypes = [ctypes.c_uint32]
    lib.rssust_hook_clear_all.argtypes = []
    lib.rssust_bridge_free.argtypes = [ctypes.c_void_p]
    lib.rssust_bridge_route.argtypes = [ctypes.c_char_p]
    lib.rssust_bridge_route.restype = Report
    for name in (
        "rssust_bridge_sanitize_xml_text",
        "rssust_bridge_strip_script_style",
        "rssust_bridge_truncate",
        "rssust_bridge_now",
        "rssust_bridge_rfc3339_to_rss",
        "rssust_bridge_param_get",
    ):
        fn = getattr(lib, name)
        fn.argtypes = [ctypes.c_char_p] if name != "rssust_bridge_param_get" else [ctypes.c_char_p, ctypes.c_char_p]
        fn.restype = ctypes.c_void_p
    lib.rssust_bridge_truncate.argtypes = [ctypes.c_char_p, ctypes.c_size_t]
    lib.rssust_bridge_now.argtypes = []
    lib.rssust_bridge_resolve_url.argtypes = [ctypes.c_char_p, ctypes.c_char_p]
    lib.rssust_bridge_resolve_url.restype = ctypes.c_void_p
    lib.rssust_bridge_date_str_to_rss.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p]
    lib.rssust_bridge_date_str_to_rss.restype = ctypes.c_void_p
    lib.rssust_bridge_build_rss.argtypes = [
        ctypes.c_char_p,
        ctypes.c_char_p,
        ctypes.c_char_p,
        ctypes.c_void_p,
        ctypes.c_size_t,
    ]
    lib.rssust_bridge_build_rss.restype = Report


def take_string(lib, ptr):
    try:
        return ctypes.string_at(ptr).decode("utf-8")
    finally:
        lib.rssust_bridge_free(ptr)


def write_out(lib, out_message, text):
    if text is None:
        return
    buf = ctypes.create_string_buffer(text.encode("utf-8"))
    out_message[0] = lib.rssust_ffi_dup(buf)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--lib", default="target/debug/librssust.so")
    args = parser.parse_args()
    lib = ctypes.CDLL(str(Path(args.lib).resolve()))
    bind(lib)

    assert lib.rssust_ffi_abi_version() == 1
    assert lib.rssust_hook_abi_version() == 1
    assert lib.rssust_hook_fallback() == HOOK_FALLBACK
    print("ABI version: 1")

    # 1. 转接层内存 API 与全部纯 CPU 工具函数（返回字符串统一由 rssust_bridge_free 释放）
    ptr = lib.rssust_ffi_alloc(16)
    assert ptr
    ctypes.memmove(ptr, b"allocated\0", 10)
    assert take_string(lib, ptr) == "allocated"
    dup = lib.rssust_ffi_dup(b"duplicated")
    assert ctypes.string_at(dup) == b"duplicated"
    lib.rssust_hook_free_report_message(dup)
    assert lib.rssust_ffi_dup(None) is None

    assert take_string(lib, lib.rssust_bridge_param_get(b"limit=3&q=hello%20world", b"q")) == "hello world"
    assert lib.rssust_bridge_param_get(b"limit=3", b"missing") is None
    assert take_string(lib, lib.rssust_bridge_sanitize_xml_text(b"a\x05b")) == "ab"
    assert take_string(lib, lib.rssust_bridge_strip_script_style(b"a<script>x</script>b")) == "ab"
    assert take_string(lib, lib.rssust_bridge_truncate(b"abcdef", 3)) == "abc…"
    assert "," in take_string(lib, lib.rssust_bridge_now())
    assert "2026" in take_string(lib, lib.rssust_bridge_rfc3339_to_rss(b"2026-12-25T08:00:00Z"))
    assert "2026" in take_string(lib, lib.rssust_bridge_date_str_to_rss(b"2026-12-25", b"%Y-%m-%d", b"+0800"))
    assert take_string(lib, lib.rssust_bridge_resolve_url(b"a/b", b"https://example.com/x/")) == "https://example.com/x/a/b"

    item = FfiRssItem(b"Item", b"https://example.com/item", None, None, None)
    rep = lib.rssust_bridge_build_rss(b"Demo", b"https://example.com", b"desc", ctypes.byref(item), 1)
    assert rep.status == 200, rep.status
    assert "<title>Item</title>" in take_string(lib, rep.message)
    rep = lib.rssust_bridge_build_rss(b"Demo", b"https://example.com", b"desc", None, 0)
    assert rep.status == 200
    take_string(lib, rep.message)
    rep = lib.rssust_bridge_build_rss(b"Demo", b"https://example.com", b"desc", None, 1)
    assert rep.status == 400, rep.status
    take_string(lib, rep.message)
    print("bridge utilities: ok")

    # 未注册钩子时，路由转发走默认逻辑
    rep = lib.rssust_bridge_route(b"/__ffi_no_such_route__")
    assert rep.status == 404, rep.status
    take_string(lib, rep.message)

    # 2. ROUTE 钩子：自定义逻辑生成 RSS
    @ROUTE_CB
    def route_hook(path, query, out_message):
        text = f"custom path={path.decode()} query={query.decode()}"
        write_out(lib, out_message, text)
        return 200

    lib.rssust_hook_set_route(ctypes.cast(route_hook, ctypes.c_void_p))
    rep = lib.rssust_bridge_route(b"/my_route?limit=2")
    assert rep.status == 200, rep.status
    assert take_string(lib, rep.message) == 'custom path=/my_route query={"limit":"2"}'
    print("ROUTE hook takeover: ok")

    # 3. ROUTE 回退：返回 -1 后走默认逻辑（未注册路由 404）
    @ROUTE_CB
    def decline_route(_path, _query, _out_message):
        return HOOK_FALLBACK

    lib.rssust_hook_set_route(ctypes.cast(decline_route, ctypes.c_void_p))
    rep = lib.rssust_bridge_route(b"/hook_not_registered_route")
    assert rep.status == 404, rep.status
    take_string(lib, rep.message)
    lib.rssust_hook_clear(HOOK_ROUTE)
    print("ROUTE hook fallback: ok")

    # 3b. ROUTE 错误映射：非 200/-1 的状态码与错误信息透传
    @ROUTE_CB
    def error_route(_path, _query, out_message):
        write_out(lib, out_message, "custom unavailable")
        return 503

    lib.rssust_hook_set_route(ctypes.cast(error_route, ctypes.c_void_p))
    rep = lib.rssust_bridge_route(b"/any")
    assert rep.status == 503, rep.status
    assert take_string(lib, rep.message) == "custom unavailable"
    lib.rssust_hook_set_route(None)
    print("ROUTE hook error status: ok")

    # 4. FETCH 钩子：离线替换 crates.io 上游响应，验证爬虫上游可替换
    fake_json = json.dumps(
        {
            "crates": [
                {
                    "name": "hooked_crate",
                    "max_stable_version": "1.2.3",
                    "description": "from fetch hook",
                    "downloads": 42,
                    "recent_downloads": 1,
                }
            ]
        }
    )

    @FETCH_CB
    def fetch_hook(_method, _url, _headers, _body, out_message):
        write_out(lib, out_message, fake_json)
        return 200

    lib.rssust_hook_set_fetch(ctypes.cast(fetch_hook, ctypes.c_void_p))
    rep = lib.rssust_bridge_route(b"/crates_new?count=1")
    assert rep.status == 200, rep.status
    rss = take_string(lib, rep.message)
    assert "hooked_crate v1.2.3" in rss, rss[:200]
    lib.rssust_hook_clear_all()
    print("FETCH hook upstream replacement: ok")

    # 5. SERVE 钩子：外部宿主可同步触发（返回 1 表示接管，0 表示回退）
    @SERVE_CB
    def serve_takeover():
        return 0

    @SERVE_CB
    def serve_decline():
        return HOOK_FALLBACK

    @SERVE_CB
    def serve_error():
        return 42

    assert lib.rssust_hook_serve_takeover() == 0
    lib.rssust_hook_set_serve(ctypes.cast(serve_takeover, ctypes.c_void_p))
    assert lib.rssust_hook_serve_takeover() == 1
    lib.rssust_hook_set_serve(ctypes.cast(serve_decline, ctypes.c_void_p))
    assert lib.rssust_hook_serve_takeover() == 0
    lib.rssust_hook_set_serve(ctypes.cast(serve_error, ctypes.c_void_p))
    assert lib.rssust_hook_serve_takeover() == 0
    lib.rssust_hook_clear_all()
    assert lib.rssust_hook_serve_takeover() == 0
    print("SERVE hook takeover/fallback: ok")

    print("ALL OK")


if __name__ == "__main__":
    sys.exit(main())
