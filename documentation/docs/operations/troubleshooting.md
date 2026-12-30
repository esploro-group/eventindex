# Troubleshooting

## Quick checks

```bash
curl -s localhost:8080/health               # terminal API is up
eventindex-mcp --list-tools | head          # MCP binary runs and lists its tools
eventindex-mcp --self-check                 # one ok/FAIL line per check, non-zero exit on failure
RUST_LOG=debug eventindex-api               # verbose API logs
```

See [Monitoring](monitoring.md) for where each binary writes its logs.

## Build fails

The first build compiles DuckDB and Lua from source. Install a C/C++
toolchain, `cmake`, `pkg-config` and the OpenSSL headers (these are what the
`Dockerfile` installs):

```bash
sudo apt-get install -y build-essential cmake pkg-config libssl-dev
```

A full workspace build needs several GB of disk for `target/`. Setting
`CARGO_PROFILE_DEV_DEBUG=0` (as CI does) reduces that considerably.

## `eventindex-api` will not start

**Address already in use.** Another process holds the port. Pick a different
one:

```bash
eventindex-api --port 8081          # or API_PORT=8081
```

**Not reachable from another machine or container.** The default bind address
is `127.0.0.1`. Use `--host 0.0.0.0` (the container image already does) with
an API key (`EVENTINDEX_API_TOKEN`); see [Authentication](../api/authentication.md).

**`refusing to serve the API without authentication`.** A non-loopback
`--host` needs an API key. Set `EVENTINDEX_API_TOKEN` or `--token-file`, or
pass `--insecure-allow-no-auth` only if another layer authenticates every
request.

**`--auth static-token needs EVENTINDEX_API_TOKEN or --token-file`.** The
container image requires a key: `docker run -e EVENTINDEX_API_TOKEN=... ...`.

## API returns 401 or 403

`401`: the request has no `Authorization: Bearer <key>` header, or the key is
not one the server was started with. `403`: the key is valid but its role or
hedger does not allow the request (orders need `cfo` or `treasury`).

## API returns 404

Handler-level errors currently return HTTP 404 with an error envelope,
whatever the cause:

```json
{"success": false, "error": "...", "timestamp": "..."}
```

Check the identifiers against the demo dataset:

```bash
curl -s localhost:8080/api/v1/hedgers       # valid hedger ids
curl -s localhost:8080/api/v1/surfaces      # valid surface ids
```

Analytics routes that take `resolution_date` (`/probability/{surface_id}`,
`/heatmap/{surface_id}`) require it as an RFC 3339 timestamp, and
`/analytics/correlation` needs at least two comma-separated ids in `surfaces`.
The full route list is in `openapi/eventindex.openapi.yaml`.

## Orders do not appear anywhere

Expected. `POST /api/v1/portfolio/{hedger_id}/orders` returns `202 Accepted`
with an order id when the compliance check passes, but the reference server
does not route orders to any venue or fill them, so positions do not change.
Accepted orders are listed by `GET .../orders` until the server restarts.

## An order returns 422

The compliance router rejected it. The `compliance` object in the response
lists the violations, for example `PositionLimitExceeded` when the order
would take the position past the limit (the demo hedger already holds the
10,000-contract US limit on `FDA-APPROVAL-XYZ`). See
[Orders](../api/rest-api.md#orders).

## `eventindex` (orchestrator) issues

**It wrote a new `eventindex.toml`.** If the file passed to `--config`
(default `eventindex.toml` in the working directory) does not exist, the
orchestrator writes a default one and starts with it.

**`Failed to parse configuration file`.** The TOML is invalid or a required
key is missing. Every section (`[system]`, `[messaging]`, `[storage]`,
`[crypto]`, `[modules]`) and every non-optional key must be present; compare
with the `eventindex.toml` at the repository root and
[Configuration](../getting-started/configuration.md).

**Permission denied on startup.** The orchestrator creates the
`sled_path`, `parquet_export_path`, `keystore_path` and reporting
`output_path` directories; the user running it needs write access to them.

**`Unknown feature: ...` in the logs.** `--features` only accepts modules that
were compiled in. Build with the matching Cargo feature, for example:

```bash
cargo build -p eventindex-core --features market-engine,compliance-router
./target/debug/eventindex --features market-engine,compliance-router
```

**No log output.** The orchestrator logs JSON at `error` level unless
`RUST_LOG` is set. Run with `RUST_LOG=info`.

## MCP client cannot start `eventindex-mcp`

- Use an absolute path (`which eventindex-mcp`); Claude Desktop on macOS does
  not inherit your shell `PATH`.
- Nothing may write to stdout except the MCP protocol. Logs go to stderr.
- `examples/mcp/smoke.py` exercises the server with the official MCP Python
  SDK and is the quickest way to see whether the binary works:

```bash
uv run --no-project --with mcp python examples/mcp/smoke.py
```

## Getting help

Open an issue at
[github.com/esploro-group/eventindex](https://github.com/esploro-group/eventindex/issues)
with the command you ran, the commit you built, and logs captured with
`RUST_LOG=debug`. Report security problems privately to
[hello@esploro.group](mailto:hello@esploro.group) (see `SECURITY.md`).
