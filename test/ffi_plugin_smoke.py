#!/usr/bin/env python3
"""ffi-plugins 服务端插件加载冒烟测试（需要 cc 与 --features ffi-plugins 构建的二进制）。

用法：
  cargo build --features ffi-plugins
  python3 test/ffi_plugin_smoke.py --bin ./target/debug/rssust
"""
from __future__ import annotations

import argparse
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

PLUGIN_C = r'''
#include <stdint.h>
#include <string.h>

typedef struct Report { int32_t status; char *message; } Report;
typedef int32_t (*ServeHook)(void);
typedef int32_t (*FetchHook)(const char *, const char *, const char *, const char *, char **);
typedef int32_t (*RouteHook)(const char *, const char *, char **);

typedef struct PluginHostApi {
    uint32_t abi_version;
    void (*set_route)(RouteHook);
    void (*set_fetch)(FetchHook);
    void (*set_serve)(ServeHook);
    void (*clear_all)(void);
    char *(*ffi_alloc)(size_t);
    char *(*ffi_dup)(const char *);
    void (*free)(char *);
    Report (*bridge_route)(const char *);
} PluginHostApi;

static PluginHostApi g;

static int32_t plugin_route(const char *path, const char *query_json, char **out_message) {
    (void)query_json;
    if (out_message && path && strcmp(path, "/from_plugin") == 0) {
        *out_message = g.ffi_dup("<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>plugin</title><link>https://example.com</link><description>p</description></channel></rss>");
        return 200;
    }
    return -1;
}

uint32_t rssust_plugin_init(const PluginHostApi *api) {
    if (!api || api->abi_version != 1) return 0;
    g = *api;
    g.set_route(plugin_route);
    return 1;
}
'''


def req(url: str, timeout: float = 5.0):
    r = urllib.request.Request(url)
    try:
        with urllib.request.urlopen(r, timeout=timeout) as resp:
            return resp.status, resp.read()
    except urllib.error.HTTPError as e:
        return e.code, e.read()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--bin', default='./target/debug/rssust')
    ap.add_argument('--port', type=int, default=17878)
    args = ap.parse_args()

    cc = shutil.which('cc') or shutil.which('gcc')
    if not cc:
        print('SKIP: no C compiler')
        return 0

    src = Path(args.bin).resolve()
    if not src.exists():
        print(f'FAIL: binary not found: {src}', file=sys.stderr)
        return 2

    with tempfile.TemporaryDirectory() as td:
        root = Path(td)
        plugins = root / 'plugins'
        plugins.mkdir()
        (root / 'config.toml').write_text(f'[server]\nport = {args.port}\nmax_concurrent = 4\ntimeout = 10\n')
        plugin_c = root / 'plugin.c'
        plugin_c.write_text(PLUGIN_C)
        so = plugins / ('librssust_test_plugin.' + ('dylib' if sys.platform == 'darwin' else 'dll' if os.name == 'nt' else 'so'))
        subprocess.check_call([cc, '-shared', '-fPIC', '-O2', '-o', str(so), str(plugin_c)])
        bin_path = root / ('rssust.exe' if os.name == 'nt' else 'rssust')
        shutil.copy2(src, bin_path)
        os.chmod(bin_path, 0o755)
        log = open(root / 'server.log', 'wb')
        proc = subprocess.Popen([str(bin_path)], cwd=root, stdout=log, stderr=subprocess.STDOUT)
        try:
            base = f'http://127.0.0.1:{args.port}'
            deadline = time.time() + 10
            ok = False
            while time.time() < deadline:
                if proc.poll() is not None:
                    break
                try:
                    req(base + '/__wait__', timeout=1)
                    ok = True
                    break
                except Exception:
                    time.sleep(0.2)
            if not ok and proc.poll() is not None:
                print('FAIL: server exited early', file=sys.stderr)
                print(Path(root / 'server.log').read_text()[-2000:], file=sys.stderr)
                return 1

            status, body = req(base + '/from_plugin')
            assert status == 200, (status, body[:200])
            assert b'<title>plugin</title>' in body, body[:200]
            print('plugin route: ok')

            status, _ = req(base + '/__nope__')
            assert status == 404, status
            print('fallback 404: ok')

            log.flush(); log.close()
            text = (root / 'server.log').read_text(errors='ignore')
            assert 'Loaded plugin' in text, 'plugin load log missing'
            print('plugin load log: ok')
            print('ALL OK')
            return 0
        finally:
            proc.send_signal(signal.SIGTERM)
            try:
                proc.wait(timeout=3)
            except Exception:
                proc.kill()
                proc.wait(timeout=3)
            log.close()
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
