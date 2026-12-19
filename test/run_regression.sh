#!/usr/bin/env bash
set -euo pipefail

BIN="${BIN:-./target/release/rssust}"
PORT="${PORT:-7878}"
BASE="http://127.0.0.1:${PORT}"

if [ ! -x "$BIN" ]; then
  echo "building $BIN ..."
  cargo build --release
fi

echo "== CLI smoke =="
python3 test/cli_smoke.py --bin "$BIN"

echo "== HTTP regression =="
# 用临时 HOME/工作目录隔离配置副作用不现实（config 在 exe 同目录），这里只做本地冒烟
"$BIN" >/tmp/rssust-regression.log 2>&1 &
PID=$!
cleanup() {
  kill "$PID" >/dev/null 2>&1 || true
  wait "$PID" >/dev/null 2>&1 || true
}
trap cleanup EXIT

python3 test/http_regression.py --base "$BASE"
echo "ALL PASS"
