#!/bin/bash
set -u

if [ $# -ne 2 ]; then
  echo "usage: run_trace.sh <out.log> <gdb script>" >&2
  exit 2
fi

if [ -z "${BDS_DIR:-}" ]; then
  echo "BDS_DIR must point at a Linux BDS folder" >&2
  exit 2
fi

[ -f "$2" ] || { echo "gdb script not found: $2" >&2; exit 2; }
out="$(realpath -m "$1")"
gdb_script="$(realpath "$2")"
export TOOLS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if [ -n "${GDB_HOME:-}" ]; then
  gdb_bin="$GDB_HOME/usr/bin/gdb"
  export LD_LIBRARY_PATH="$GDB_HOME/usr/lib/x86_64-linux-gnu:."
else
  gdb_bin="$(command -v gdb)" || { echo "gdb not found, install it or set GDB_HOME" >&2; exit 2; }
  export LD_LIBRARY_PATH="."
fi

level="trace"
done_marker="^POOLS"
timeout_seconds=900

cd "$BDS_DIR" || exit 1

sed -i -E "s/^level-name=.*/level-name=$level/; s/^server-port=.*/server-port=19601/; s/^server-portv6=.*/server-portv6=19602/" server.properties
rm -rf "worlds/$level"

: > "$out"
( tail -f /dev/null | "$gdb_bin" -batch -x "$gdb_script" --args ./bedrock_server > "$out" 2>&1 ) &

for _ in $(seq 1 "$timeout_seconds"); do
  grep -Eq "$done_marker" "$out" && break
  sleep 1
done

sleep 3
pkill -f bedrock_server
sleep 2
pkill -f "tail -f /dev/null"

grep -Eq "$done_marker" "$out" || { echo "the registry was not dumped within $timeout_seconds seconds, see $out" >&2; exit 1; }
