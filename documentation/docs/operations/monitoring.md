# Monitoring

EventIndex currently offers a liveness endpoint and structured logs. There is
no metrics endpoint, Prometheus exporter or tracing exporter yet.

!!! note
    `eventindex.toml` contains `[system].metrics_port`, but nothing listens on
    it today.

## Health check

`eventindex-api` serves `GET /health`:

```bash
curl -s localhost:8080/health
```

```json
{"status":"healthy","version":"0.1.0","uptime_seconds":42}
```

The handler always returns `healthy` while the process is serving requests;
`uptime_seconds` is the number of whole seconds since the server started. The
`runtime` container image uses this endpoint for its Docker `HEALTHCHECK`.

The `eventindex` orchestrator has no HTTP endpoint. It calls each loaded
module's health check every `[system].health_check_interval_secs` seconds. Healthy
modules are logged at `debug`, degraded ones at `warn` and unhealthy ones at
`error`.

## Logging

All three binaries log with [`tracing`](https://docs.rs/tracing) and take
their filter from `RUST_LOG` (for example `RUST_LOG=debug` or
`RUST_LOG=api_gateway=debug,info`).

| Binary | Format | Destination | Default level |
|---|---|---|---|
| `eventindex` | JSON, one object per line | stdout | `--log-level` (default `info`) |
| `eventindex-api` | human-readable text | stdout | `info` |
| `eventindex-mcp` | human-readable text, no ANSI colours | stderr (stdout carries MCP) | `warn` |

`eventindex-api` adds `tower-http`'s `TraceLayer`, so request spans appear at
`RUST_LOG=tower_http=debug`.

The container images set `RUST_LOG=info` (`runtime`) and `RUST_LOG=warn`
(`mcp`); override with `docker run -e RUST_LOG=debug ...`.

!!! note
    For the orchestrator, `RUST_LOG` takes precedence over `--log-level` when
    both are set.
