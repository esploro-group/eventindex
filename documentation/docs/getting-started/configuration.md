# Configuration

EventIndex has three binaries, configured as follows:

| Binary | Configured by |
|---|---|
| `eventindex` (orchestrator) | `eventindex.toml` plus CLI flags |
| `eventindex-api` (terminal REST API) | CLI flags / `API_HOST`, `API_PORT` |
| `eventindex-mcp` (MCP server) | CLI flags / `EVENTINDEX_CONFIG` |

All three read `RUST_LOG`. There is no other environment-variable
configuration and no layering of environment variables over the TOML file.

## Environment variables

These are the only environment variables the code reads. `.env.example` in
the repository root lists them.

| Variable | Used by | Default | Meaning |
|---|---|---|---|
| `RUST_LOG` | all | `info` for `eventindex-api`, `warn` for `eventindex-mcp`; for `eventindex`, the `--log-level` value | [`tracing` EnvFilter](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html) directive, e.g. `info,api_gateway=debug` |
| `API_HOST` | `eventindex-api` | `127.0.0.1` | Interface to bind (same as `--host`) |
| `API_PORT` | `eventindex-api` | `8080` | Port to bind (same as `--port`) |
| `EVENTINDEX_CONFIG` | `eventindex-mcp` | unset | Path to an `eventindex.toml` (same as `--config`) |

A CLI flag overrides the matching environment variable.

## Command-line flags

### `eventindex`

| Flag | Default | Meaning |
|---|---|---|
| `-c`, `--config <FILE>` | `eventindex.toml` | Configuration file. If it does not exist, a default one is written to that path and used. |
| `-f`, `--features <LIST>` | `orchestrator` | Comma-separated modules to start: `market-engine`, `compliance-router`, `oracle`, `data-engine`, `api-gateway`, `audit`, `reporting`. A module is only available if the binary was built with the Cargo feature of the same name (for example `cargo build -p eventindex-core --features market-engine,compliance-router`); otherwise it is logged as an unknown feature and skipped. |
| `-l`, `--log-level <LEVEL>` | `info` | Log filter used when `RUST_LOG` is unset. |

The orchestrator logs JSON to stdout and runs until Ctrl+C.

### `eventindex-api`

| Flag | Env | Default |
|---|---|---|
| `--host <HOST>` | `API_HOST` | `127.0.0.1` |
| `--port <PORT>` | `API_PORT` | `8080` |
| `--events <FILE>` | `EVENTINDEX_EVENTS` | none: the demo surfaces ([events file](#events-file)) |

`eventindex-api` does not read `eventindex.toml`. It serves the built-in demo
dataset; `--events` replaces the listed surfaces.

### `eventindex-mcp`

| Flag | Env | Meaning |
|---|---|---|
| `-c`, `--config <FILE>` | `EVENTINDEX_CONFIG` | Optional `eventindex.toml`; its `[modules.compliance_router].blocked_taxonomies` are added to the default compliance policy. |
| `--events <FILE>` | `EVENTINDEX_EVENTS` | Optional [events file](#events-file), listed instead of the demo surfaces. |
| `--list-tools` | | Print the tool catalogue as JSON and exit. |
| `--self-check` | | Run the doctor checks (tool catalogue, `list_hedgers`, a blocked `sports` order) with the same policy as a normal start, print one `ok` or `FAIL` line per check and exit non-zero if any fails. |

Logs go to stderr because stdout carries the MCP protocol.

## Events file

`--events <FILE>` on `eventindex-api` and `eventindex-mcp` loads a calendar of
scheduled events with absolute dates. The surface list (`GET /api/v1/surfaces`
and the `list_surfaces` tool) then holds exactly the events in the file, in
place of the demo surfaces. The demo hedger's portfolio, the market snapshots
and the price history do not change.

The file is a JSON array of objects, or a CSV file with a header row, chosen by
the `.json` or `.csv` extension. Every event needs all six fields:

| Field | Meaning |
|---|---|
| `event_id` | Unique id, returned as `surface_id` |
| `name` | Display name |
| `category` | `Regulatory`, `Macro`, `Infrastructure`, `Commodity`, `Corporate` or `Technology` |
| `scheduled_at` | UTC time in RFC 3339, such as `2027-01-13T13:30:00Z`, returned as `expected_resolution` |
| `source` | Where the date comes from |
| `affected_assets` | Assets the event affects: a JSON array, or one CSV cell separated by `;`. It may be empty |

[`examples/events.json`](https://github.com/esploro-group/eventindex/blob/main/examples/events.json)
and [`examples/events.csv`](https://github.com/esploro-group/eventindex/blob/main/examples/events.csv)
hold the same three sample events.

At start-up the binary reports the number of events and the sha256 of the file:
`eventindex-api` in its log at the `info` level, `eventindex-mcp` on stderr. A
duplicate id, a time that is not UTC, an unknown category or a missing or empty
field stops start-up with an error that names the file, the row and the field.

## `eventindex.toml`

The schema is defined in `crates/eventindex-core/src/config.rs`; the
repository ships a complete example as `eventindex.toml`. The `[system]`,
`[messaging]`, `[storage]` and `[crypto]` sections are required, and within
them every key is required unless marked optional below. Each `[modules.*]`
section is optional, but if present all of its keys are required.

On load the orchestrator checks that `system.api_port` and
`system.metrics_port` are non-zero, `messaging.control_endpoint` and
`storage.sled_path` are non-empty, and every `blocked_jurisdictions` entry is
a valid code and `crypto.keystore_path` is non-empty. It then creates the
`sled_path`, `parquet_export_path` and (if `[modules.reporting]` is present)
`output_path` directories. The keystore directory is created, mode `0700`,
when the signing keys are loaded (see [Signing keys](#signing-keys)).

!!! note "Many keys are not consumed yet"
    The schema is ahead of the implementation. The "Used today" column marks
    the keys that currently change behaviour; the rest are parsed and
    validated but not yet read by any module. In particular, the orchestrator
    does not start an HTTP server, a metrics endpoint or network messaging
    sockets.

### `[system]`

| Key | Type | Example | Used today |
|---|---|---|---|
| `node_id` | string | `"eventindex-node-1"` | |
| `cluster_name` | string | `"eventindex-cluster"` | |
| `bind_address` | string | `"127.0.0.1"` | |
| `api_port` | integer | `8080` | validated only |
| `metrics_port` | integer | `9090` | validated only |
| `health_check_interval_secs` | integer | `30` | yes: interval of the orchestrator's module health checks |

### `[messaging]`

| Key | Type | Example |
|---|---|---|
| `control_endpoint` | string | `"tcp://127.0.0.1:5555"` |
| `market_data_endpoint` | string | `"tcp://127.0.0.1:5556"` |
| `audit_endpoint` | string | `"tcp://127.0.0.1:5557"` |
| `oracle_endpoint` | string | `"tcp://127.0.0.1:5558"` |
| `connection_timeout_ms` | integer | `5000` |
| `reconnection_interval_ms` | integer | `1000` |
| `max_message_size` | integer | `1048576` |

Not used today: the orchestrator passes messages between modules over
in-process channels.

### `[storage]`

| Key | Type | Example | Used today |
|---|---|---|---|
| `sled_path` | string | `"./data/sled"` | directory created |
| `max_cache_size` | integer | `1073741824` | |
| `sync_interval_secs` | integer | `60` | |
| `snapshot_interval_secs` | integer | `3600` | |
| `parquet_export_path` | string | `"./data/exports"` | directory created |
| `s3_bucket` | string, optional | | |
| `postgres_url` | string, optional | | |

### `[crypto]`

| Key | Type | Example | Used today |
|---|---|---|---|
| `keystore_path` | string | `"./keys"` | yes: the signing keys are loaded from, and on first start written to, this directory |
| `key_derivation_seed` | hex string, optional | | deprecated: derives all keys from a 128-byte seed instead of using the keystore |
| `rotate_keys_interval_hours` | integer, optional | | |

#### Signing keys

The orchestrator signs with one Ed25519 key per domain: `market`, `oracle`,
`audit` and `compliance`. They live in `keystore_path`:

| File | Contents | Mode |
|---|---|---|
| `<domain>.key` | the current private key (JSON, hex) | `0600` |
| `<domain>.public.json` | every public key the domain has had, oldest first; the last one is current | `0644` |

On the first start each domain gets a new key, written to disk before
anything is signed with it. Later starts load the same keys, so records
signed in one run verify against the same signer in the next. Start-up
stops with an error, and never falls back to a new in-memory key, if a
private key file can be read or written by the group or others
(`chmod 600` it), cannot be parsed, does not match the current public key,
or is missing while its public key file exists. Key ids are the first 8
bytes of SHA-256 over the public key, in hex; start-up logs them, and never
logs private keys.

```bash
# Replace the audit key. The old public key is kept, verify-only, with a
# signature by the old key naming the new one. Restart the orchestrator to
# sign with the new key.
eventindex -c eventindex.toml keys rotate --domain audit

# Every current and retired public key as JSON, for auditors and for the
# oracle's publisher_keys. Reads only the .public.json files.
eventindex -c eventindex.toml keys export-public --output public-keys.json
```

The audit module signs with the `audit` key and also trusts the audit keys
retired by earlier rotations, so events written before a rotation still
verify. Keep the `.public.json` files, or an export, for as long as the
records they verify (the audit retention default is seven years).

Back up the keystore directory, keep it out of version control (the
repository's `.gitignore` excludes `/keys/`), and treat a key file on disk as
suitable for local use and single hosts only. For production, hardware-backed
or managed key storage (PKCS#11, a cloud KMS) is the intended path; it is not
implemented yet.

For tests and throwaway environments, `EVENTINDEX_KEY_DERIVATION_SEED` (hex,
at least 128 bytes, for example `openssl rand -hex 128`) derives all keys
from a seed and skips the keystore. `[crypto].key_derivation_seed` does the
same from the file, logs a deprecation warning, and keeps the root secret
next to ordinary settings: do not use it.

### `[modules.market_engine]`

Passed to the market-engine module when `--features market-engine` is enabled.

| Key | Type | Example |
|---|---|---|
| `tick_size` | float | `0.01` |
| `min_order_quantity` | integer | `1` |
| `max_order_quantity` | integer | `1000000` |
| `order_timeout_secs` | integer | `86400` |
| `matching_interval_ms` | integer | `100` |

### `[modules.compliance_router]`

| Key | Type | Example | Used today |
|---|---|---|---|
| `policy_refresh_interval_secs` | integer | `300` | |
| `wasm_module_timeout_ms` | integer | `1000` | |
| `max_wasm_memory_mb` | integer | `32` | |
| `blocked_taxonomies` | list of strings | seven entries (see example below) | yes |
| `blocked_jurisdictions` | list of strings | `["GB", "EU", "CA", "AU", "SG"]` | yes |

- **`blocked_taxonomies`** extends the policy's default blocked set
  (`terrorism`, `assassination`, `war`, `gaming` from 17 CFR 40.11(a)(1), plus
  `sports`, `entertainment`, `elections`, `celebrity` as product policy; see
  [Compliance](../features/compliance.md#default-policy)). Matching is
  case-insensitive. It cannot remove a default.
- **`blocked_jurisdictions`** lists ISO 3166-1 alpha-2 codes in which retail
  participation is blocked; institutional hedgers remain allowed. Use `GB` for
  the United Kingdom: `UK` is rejected with an error. `EU` is accepted as
  shorthand for the EU member states in the default policy. A code with no
  rule in the default policy gets a new institutional-only rule.

The orchestrator applies both lists when it starts with
`--features compliance-router`. `eventindex-mcp --config` applies
`blocked_taxonomies` only.

```toml
[modules.compliance_router]
policy_refresh_interval_secs = 300
wasm_module_timeout_ms = 1000
max_wasm_memory_mb = 32
blocked_taxonomies = ["sports", "entertainment", "crime", "assassination", "mass-casualty", "lottery", "youth"]
blocked_jurisdictions = ["GB", "EU", "CA", "AU", "SG"]
```

### `[modules.oracle]`

| Key | Type | Example |
|---|---|---|
| `aggregation_window_secs` | integer | `300` |
| `min_confidence_threshold` | float | `0.7` |
| `dispute_window_hours` | integer | `24` |
| `feed_sources` | table | `[modules.oracle.feed_sources]` (may be empty) |

Each entry under `feed_sources` is keyed by the source id (the
`FeedSource::primary_id()` of the feeds it publishes) and has `source_type`
(string), optional `endpoint` and `api_key`, `refresh_interval_secs`,
`reliability_weight`, `publisher_keys` (list of hex-encoded Ed25519 public
keys, default empty) and `first_party_adjudicator` (bool, default `false`).
The oracle module reads `publisher_keys` and `first_party_adjudicator` to
decide which feeds it accepts; the other keys are not consumed yet. See
[Publisher keys](../features/oracle.md#publisher-keys).

### `[modules.data_engine]`

| Key | Type | Example |
|---|---|---|
| `duckdb_path` | string | `"./data/analytics.duckdb"` |
| `parquet_batch_size` | integer | `10000` |
| `analytics_refresh_interval_secs` | integer | `3600` |
| `forecasting_models` | list of strings | `["bayesian", "ensemble"]` |

### `[modules.api_gateway]`

| Key | Type | Example |
|---|---|---|
| `rest_port` | integer | `8080` |
| `grpc_port` | integer | `8081` |
| `websocket_port` | integer | `8082` |
| `max_connections` | integer | `1000` |
| `rate_limit_per_minute` | integer | `1000` |
| `cors_origins` | list of strings | `[]` |

Not used today. To serve the REST API, run `eventindex-api`; its CORS
origins and API keys are set with flags and environment variables (see
[Authentication](../api/authentication.md)).

### `[modules.audit]`

| Key | Type | Example |
|---|---|---|
| `batch_size` | integer | `1000` |
| `flush_interval_secs` | integer | `60` |
| `retention_days` | integer | `2555` |
| `compression_enabled` | bool | `true` |

### `[modules.reporting]`

| Key | Type | Example | Used today |
|---|---|---|---|
| `output_path` | string | `"./reports"` | directory created |
| `daily_reports_enabled` | bool | `true` | |
| `weekly_reports_enabled` | bool | `true` | |
| `cftc_reporting_enabled` | bool | `true` | |
| `export_formats` | list of strings | `["json", "csv"]` | |

## Docker

The `runtime` image copies the repository's `eventindex.toml` to
`/app/config/config.toml` and runs `eventindex-api`, which does not read it.
To run the orchestrator in the container instead:

```bash
docker run --rm -v "$PWD/eventindex.toml:/app/config/config.toml:ro" \
  ghcr.io/esploro-group/eventindex:latest \
  eventindex --config /app/config/config.toml
```

The published image builds `eventindex` with default features only, so
`--features` other than `orchestrator` have no effect there. See
[Deployment](../operations/deployment.md).
