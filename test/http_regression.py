#!/usr/bin/env python3
"""HTTP 回归测试（默认不访问外网上游路由）。"""

from __future__ import annotations

import argparse
import http.client
import json
import socket
import sys
import time
import urllib.error
import urllib.request
from urllib.parse import urlsplit


def req(method: str, url: str, timeout: float = 10.0) -> tuple[int, dict[str, str], bytes]:
    r = urllib.request.Request(url, method=method)
    try:
        with urllib.request.urlopen(r, timeout=timeout) as resp:
            body = resp.read()
            headers = {k.lower(): v for k, v in resp.headers.items()}
            return resp.status, headers, body
    except urllib.error.HTTPError as e:
        body = e.read()
        headers = {k.lower(): v for k, v in e.headers.items()}
        return e.code, headers, body


def raw_head(base: str, path: str, timeout: float = 10.0) -> tuple[int, dict[str, str], bytes]:
    """用原始 socket 发 HEAD，确保能观察到‘不应有 body’。"""
    u = urlsplit(base)
    host = u.hostname or "127.0.0.1"
    port = u.port or (443 if u.scheme == "https" else 80)
    conn = http.client.HTTPConnection(host, port, timeout=timeout)
    conn.request("HEAD", path)
    resp = conn.getresponse()
    headers = {k.lower(): v for k, v in resp.getheaders()}
    # HEAD 不应读到 body；peek 看是否有残留
    leftover = b""
    try:
        conn.sock.settimeout(0.2)
        leftover = conn.sock.recv(1) or b""
    except Exception:
        leftover = b""
    finally:
        conn.close()
    return resp.status, headers, leftover


def wait_up(base: str, timeout_s: float = 10.0) -> None:
    deadline = time.time() + timeout_s
    last = None
    while time.time() < deadline:
        try:
            code, _, _ = req("GET", base + "/", timeout=2.0)
            if code in (200, 404):
                return
        except Exception as e:
            last = e
        time.sleep(0.2)
    raise SystemExit(f"server not ready: {base} ({last})")


def must(cond: bool, msg: str) -> None:
    if not cond:
        raise SystemExit(f"[FAIL] {msg}")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", default="http://127.0.0.1:7878")
    ap.add_argument("--route", action="append", default=[], help="额外测试的路由路径，如 /solidot?limit=1（会访问外网）")
    ap.add_argument("--no-wait", action="store_true")
    args = ap.parse_args()
    base = args.base.rstrip("/")

    if not args.no_wait:
        wait_up(base)

    code, headers, body = req("GET", base + "/")
    must(code == 200, f"GET / expected 200 got {code}")
    must("text/html" in headers.get("content-type", ""), f"GET / content-type bad: {headers.get('content-type')}")
    must(len(body) > 0, "GET / empty body")
    print("[ok] GET /")

    code, headers, leftover = raw_head(base, "/")
    must(code == 200, f"HEAD / expected 200 got {code}")
    cl = headers.get("content-length")
    must(cl is not None and int(cl) > 0, f"HEAD / missing/zero content-length: {headers}")
    must(leftover == b"", f"HEAD / leaked body bytes: {leftover!r}")
    print("[ok] HEAD / no body")

    code, headers, body = req("GET", base + "/favicon.ico")
    must(code == 200, f"GET /favicon.ico expected 200 got {code}")
    must(len(body) > 0, "/favicon.ico empty")
    print("[ok] GET /favicon.ico")

    code, _, body = req("GET", base + "/__no_such_route__")
    must(code == 404, f"unknown route expected 404 got {code}")
    must(b"404" in body or b"Not Found" in body, f"unknown route body unexpected: {body[:80]!r}")
    print("[ok] unknown route 404")

    # docs: 可能没安装；两种情况都算可接受
    code, headers, body = req("GET", base + "/docs/index.html")
    if code == 200:
        must(len(body) > 0, "/docs/index.html empty")
        print("[ok] GET /docs/index.html (installed)")
    else:
        # 未安装时应返回提示页（HTML 200）或 404 文档；以当前实现为准
        print(f"[ok] GET /docs/index.html -> {code} (docs may not be installed)")

    # status 默认关闭；开了就校验结构
    code, headers, body = req("GET", base + "/status")
    if code == 200 and "application/json" in headers.get("content-type", ""):
        data = json.loads(body.decode("utf-8"))
        for k in ["status", "uptime_secs", "routes", "cache_entries", "requests", "failures"]:
            must(k in data, f"/status missing key {k}")
        print("[ok] GET /status")
    else:
        print(f"[ok] GET /status -> {code} (likely disabled)")

    for route in args.route:
        path = route if route.startswith("/") else "/" + route
        code, headers, body = req("GET", base + path, timeout=60.0)
        must(code == 200, f"GET {path} expected 200 got {code}")
        ct = headers.get("content-type", "")
        must(("xml" in ct) or ("rss" in ct) or ("json" in ct) or body.startswith(b"<?xml") or body.startswith(b"<rss"), f"GET {path} unexpected content-type {ct}")
        must(len(body) > 100, f"GET {path} body too small ({len(body)}B)")
        print(f"[ok] GET {path} ({len(body)}B)")

        code, headers, leftover = raw_head(base, path, timeout=60.0)
        must(code == 200, f"HEAD {path} expected 200 got {code}")
        cl = headers.get("content-length")
        must(cl is not None and int(cl) > 0, f"HEAD {path} missing content-length")
        must(leftover == b"", f"HEAD {path} leaked body bytes")
        print(f"[ok] HEAD {path} no body")

    print("HTTP regression: PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
