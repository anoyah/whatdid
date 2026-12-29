#!/bin/sh
set -eu

BIN="${1:-whatdid}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "=== 1. Resource Analysis ==="
"$BIN" -- sh -c 'sleep 0.1'

echo ""
echo "=== 2. Execution Timeline ==="
"$BIN" --processes -- sh -c 'sleep 0.08 & sleep 0.12 & wait'

echo ""
echo "=== 3. Filesystem Impact ==="
"$BIN" --files --root "$TMP" -- sh -c "echo hello > '$TMP/a.txt'"

echo ""
echo "=== 4. Standalone Offline HTML ==="
"$BIN" --all --html "$TMP/report.html" --root "$TMP" -- sh -c "echo world >> '$TMP/a.txt'"

echo ""
echo "=== 5. SQLite History & Compare ==="
DB="$TMP/history.db"
"$BIN" --record --tag demo --history-db "$DB" -- sh -c 'sleep 0.03'
"$BIN" --record --tag demo --history-db "$DB" -- sh -c 'sleep 0.06'
"$BIN" --history --history-db "$DB"
"$BIN" --compare 1..2 --history-db "$DB"

echo ""
echo "=== 6. Benchmark & Markdown ==="
"$BIN" --bench --runs 3 --warmup 1 --markdown -- sh -c 'sleep 0.02'

echo ""
echo "=== 7. Draft 2020-12 JSON Schema ==="
"$BIN" --schema report | head -n 12
