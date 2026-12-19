#!/usr/bin/env python3
"""CLI 回归冒烟测试（不启动 HTTP 服务，不访问外网）。"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from pathlib import Path


def run(bin_path: str, *args: str, expect_ok: bool = True) -> subprocess.CompletedProcess[str]:
    cmd = [bin_path, *args]
    p = subprocess.run(cmd, text=True, capture_output=True)
    status = "ok" if p.returncode == 0 else f"exit={p.returncode}"
    print(f"$ {' '.join(cmd)}  -> {status}")
    if expect_ok and p.returncode != 0:
        sys.stdout.write(p.stdout)
        sys.stderr.write(p.stderr)
        raise SystemExit(f"command failed: {' '.join(cmd)}")
    if not expect_ok and p.returncode == 0:
        sys.stdout.write(p.stdout)
        raise SystemExit(f"command unexpectedly succeeded: {' '.join(cmd)}")
    return p


def must_contain(text: str, needle: str, ctx: str) -> None:
    if needle not in text:
        raise SystemExit(f"[FAIL] {ctx}: missing {needle!r}\n--- output ---\n{text}")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", default=os.environ.get("RSSUST_BIN", "./target/release/rssust"))
    args = ap.parse_args()
    bin_path = str(Path(args.bin))

    p = run(bin_path, "--help")
    for s in ["Usage:", "show_config", "list", "change_port"]:
        must_contain(p.stdout, s, "--help")
    must_contain(p.stdout, "config", "--help")

    p = run(bin_path, "help")
    must_contain(p.stdout, "Usage:", "help")

    p = run(bin_path, "--version")
    must_contain(p.stdout, "rssust ", "--version")
    must_contain(p.stdout, "Git revision:", "--version")

    p = run(bin_path, "version")
    must_contain(p.stdout, "rssust ", "version")

    p = run(bin_path, "list")
    must_contain(p.stdout, "Route: /", "list")
    must_contain(p.stdout, "Disabled:", "list")
    # 抽样检查几个已知路由
    for route in ["/solidot", "/spacexsi_news", "/glean_blog", "/zhihu_hot"]:
        must_contain(p.stdout, f"Route: {route},", f"list contains {route}")

    for cmd in ["show_config", "config", "print_config"]:
        p = run(bin_path, cmd)
        # 默认配置里应有这些段/键
        for s in ["[server]", "port", "[routes]"]:
            must_contain(p.stdout, s, cmd)

    p = run(bin_path, "definitely-not-a-command", expect_ok=False)
    combined = p.stdout + p.stderr
    must_contain(combined, "Unknown subcommand", "unknown command")

    print("CLI smoke: PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
