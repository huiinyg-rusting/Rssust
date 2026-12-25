#!/usr/bin/env python3
"""ffi-dynamic feature 的 C ABI 端到端示例/回归测试（仅标准库）。

先构建带 feature 的动态库：
    cargo build --lib --features ffi-dynamic

再运行：
    python3 test/ffi_dynamic_example.py --lib target/debug/librssust.so

演示内容：
- catch_unwind 边界与工具函数转接（rssust_bridge_*）
- ROUTE 钩子接管 / 回退（HOOK_FALLBACK = -1）
- FETCH 钩子替换爬虫上游（离线返回假 crates.io 响应，无需外网）
"""

import argparse
import ctypes
import json
import sys
from pathlib import Path


class Report(ctypes.Structure):
    _fields_ = [("status", ctypes.c_int32), ("message", ctypes.c_void_p)]


HOOK_FALLBACK = -1
HOOK_SERVE = 1
HOOK_FETCH = 2
HOOK_ROUTE = 3

# 钩子回调返回 int32 状态码，并通过 out_message 交出 Rust 分配的字符串指针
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
    lib.rssust_hook_set_serve.argtypes = [ctypes.c_void_p]
    lib.rssust_hook_set_fetch.argtypes = [ctypes.c_void_p]
    lib.rssust_hook_set_route.argtypes = [ctypes.c_void_p]
    lib.rssust_hook_clear.argtypes = [ctypes.c_uint32]
    lib.rssust_hook_clear_all.argtypes = []
    lib.rssust_bridge_free.argtypes = [ctypes.c_void_p]
    lib.rssust_bridge_route.argtypes = [ctypes.c_char_p]
    lib.rssust_bridge_route.restype = Report
    lib.rssust_bridge_param_get.argtypes = [ctypes.c_char_p, ctypes.c_char_p]
    lib.rssust_bridge_param_get.restype = ctypes.c_void_p
    lib.rssust_bridge_sanitize_xml_text.argtypes = [ctypes.c_char_p]
    lib.rssust_bridge_sanitize_xml_text.restype = ctypes.c_void_p
    lib.rssust_bridge_resolve_url.argtypes = [ctypes.c_char_p, ctypes.c_char_p]
    lib.rssust_bridge_resolve_url.restype = ctypes.c_void_p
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

    # 1. 转接层工具函数（所有返回字符串由 rssust_bridge_free 释放）
    assert take_string(lib, lib.rssust_bridge_param_get(b"limit=3&q=hello%20world", b"q")) == "hello world"
    assert take_string(lib, lib.rssust_bridge_resolve_url(b"a/b", b"https://example.com/x/")) == "https://example.com/x/a/b"
    print("bridge utilities: ok")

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

    print("ALL OK")


if __name__ == "__main__":
    sys.exit(main())
