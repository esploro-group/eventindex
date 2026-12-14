# Testing

## What CI runs

`.github/workflows/ci.yml` runs these on every push and pull request to
`main`. Run the same commands locally before opening a pull request.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo build --locked --bin eventindex --bin eventindex-api --bin eventindex-mcp

# Python SDK tests against a real eventindex-api
(cd sdk/python && uv run --extra dev pytest -q)

# MCP smoke test with the official MCP Python SDK
uv run --no-project --with mcp python examples/mcp/smoke.py

# OpenAPI spec validation
uv run --no-project --with openapi-spec-validator \
  openapi-spec-validator openapi/eventindex.openapi.yaml
```

CI also validates `mcp/server.json` against the MCP registry schema and builds
this documentation site with `mkdocs build`.

## Where the tests live

| Kind | Location |
|---|---|
| Unit tests | `#[cfg(test)] mod tests` inside each crate's source files |
| HTTP API tests | `crates/api-gateway/tests/http_api.rs` |
| MCP protocol tests | `crates/mcp-server/tests/mcp_protocol.rs` (in-process client over the real tool surface) |
| Cross-crate integration tests | `crates/integration-tests/src/` (`oracle_dispute.rs`, `liquidity_load.rs`, `mm_simulation.rs`, with shared data in `fixtures.rs`) |
| Benchmarks | `crates/integration-tests/benches/` (`liquidity_bench`, `oracle_bench`; Criterion) |
| Python SDK tests | `sdk/python/tests/`, including `test_openapi_contract.py` |
| MCP smoke test | `examples/mcp/smoke.py` |

`test_openapi_contract.py` checks that every route registered in
`crates/api-gateway/src/router.rs` appears in
`openapi/eventindex.openapi.yaml`, and vice versa. If you add or change a REST
route, update the spec in the same change.

## Running a subset

```bash
cargo test -p market-engine
cargo test -p compliance-router
cargo test -p eventindex-mcp          # crates/mcp-server
cargo test -p integration-tests
cargo test -p oracle -- --nocapture   # show test output
```

The Python SDK suite starts its own `eventindex-api` on a free port, so build
the binary first:

```bash
cargo build -p api-gateway --bin eventindex-api
cd sdk/python && uv run --extra dev pytest
```

`examples/mcp/smoke.py` finds `eventindex-mcp` via `EVENTINDEX_MCP_BIN`, then
`PATH`, then `target/release` and `target/debug`.

## Benchmarks

```bash
cargo bench -p integration-tests --bench liquidity_bench
cargo bench -p integration-tests --bench oracle_bench
```

Benchmarks are not run in CI.

## Disk usage

DuckDB is compiled from source and debug info roughly triples the size of
`target/`. CI sets `CARGO_PROFILE_DEV_DEBUG=0` and
`CARGO_PROFILE_TEST_DEBUG=0`; doing the same locally keeps builds manageable.
