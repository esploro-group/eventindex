#!/usr/bin/env bash
# Capture real terminal transcripts for the README screenshots, then render
# them to PNG with render.mjs. Run from the repository root after building:
#
#   cargo build --bin eventindex-api --bin eventindex-mcp
#   PLAYWRIGHT_MODULE=/path/to/node_modules/playwright scripts/screenshots/capture.sh
#
# Every line in the transcripts is produced by the commands shown in them.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="${OUT:-$ROOT/docs/assets/screenshots}"
WORK="$(mktemp -d)"
BIN="${CARGO_TARGET_DIR:-$ROOT/target}/debug"
PORT="${PORT:-8080}"
mkdir -p "$OUT"

"$BIN/eventindex-api" --port "$PORT" >"$WORK/api.log" 2>&1 &
API_PID=$!
trap 'kill $API_PID 2>/dev/null || true; rm -rf "$WORK" "$ROOT/eventindex-export"' EXIT
until curl -fsS "localhost:$PORT/health" >/dev/null 2>&1; do sleep 0.2; done

# Print the command exactly as executed, then its output.
run() {
  printf '$ %s\n' "$1"
  (cd "$ROOT" && bash -c "$1")
  printf '\n'
}

export EVENTINDEX_MCP_BIN="$BIN/eventindex-mcp"
export EVENTINDEX_API_URL="http://127.0.0.1:$PORT"

# 1. Quickstart: REST API
{
  run "curl -s localhost:$PORT/health"
  run "curl -s localhost:$PORT/api/v1/portfolio/HEDGE-PHARMA-001/summary | jq .data"
  run "curl -s localhost:$PORT/api/v1/portfolio/HEDGE-PHARMA-001/exposures | jq -c '.data[] | {exposure_id, priority, estimated_impact, probability, recommended_surface}'"
} >"$WORK/quickstart.txt"

# 2. MCP: official Python SDK smoke test
{
  run "uv run --quiet --no-project --with mcp python examples/mcp/smoke.py"
} >"$WORK/mcp.txt"

# 3. Pre-trade compliance and hedge simulation via MCP
{
  run "uv run --quiet --no-project --with mcp python scripts/screenshots/compliance_demo.py"
} >"$WORK/compliance.txt"

# 4. Python SDK + DuckDB
{
  run "uv run --quiet --no-project --with ./sdk/python --with duckdb python examples/python/treasury_report.py"
} >"$WORK/duckdb.txt"

render() { node "$ROOT/scripts/screenshots/render.mjs" "$WORK/$1.txt" "$OUT/$1.png" "$2"; }
render quickstart "eventindex-api  ·  terminal REST API"
render mcp "eventindex-mcp  ·  MCP over stdio"
render compliance "eventindex-mcp  ·  check_order_compliance"
render duckdb "eventindex-client  ·  DuckDB / Parquet export"
