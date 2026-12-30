# AGENTS.md

Notes for coding agents (and humans) working on EventIndex, a Rust workspace of
event-risk tools for treasury and risk teams: exposure and timing analytics, a
compliance policy graph, hedge simulation, a terminal REST API, an MCP server and
a Python SDK. Venue connectivity and order routing are simulated.

## Commands

These match `.github/workflows/ci.yml`. CI runs clippy with `-D warnings` and
uses `--locked`, so warnings and lockfile drift both fail the build.

```sh
cargo fmt --all -- --check                                              # format check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings   # lint
cargo test --workspace --all-features --locked                          # all Rust tests
cargo test -p compliance-router                                         # one crate
cargo build --locked --bin eventindex --bin eventindex-api --bin eventindex-mcp

# Python SDK tests start a real eventindex-api from target/debug (build it first)
(cd sdk/python && uv run --extra dev pytest -q)

# MCP smoke test with the official MCP Python SDK
uv run --no-project --with mcp python examples/mcp/smoke.py

# OpenAPI spec validation
uv run --no-project --with openapi-spec-validator openapi-spec-validator openapi/eventindex.openapi.yaml

# Docs site
(cd documentation && uv run --no-project --with-requirements requirements.txt mkdocs build --strict)
```

Toolchain: stable Rust (CI uses current stable; the README states 1.89+), a
C/C++ toolchain with `cmake` (DuckDB and Lua are compiled from source), and
[uv](https://docs.astral.sh/uv/) for the Python parts. The first build takes
several minutes and the debug `target/` directory is several GB; setting
`CARGO_PROFILE_DEV_DEBUG=0` and `CARGO_PROFILE_TEST_DEBUG=0`, as CI does,
keeps it smaller. If you use a custom `CARGO_TARGET_DIR`, the Python tests and
MCP examples look there for the binaries; `EVENTINDEX_API_BIN` and
`EVENTINDEX_MCP_BIN` override the paths.

## CI

- `ci.yml`, job `rust`: fmt, clippy, tests, binary build, Python SDK tests
  against a live `eventindex-api`, MCP smoke test, OpenAPI and `mcp/server.json`
  validation. Job `docs`: mkdocs build. Job `docker`: builds and pushes the
  container images to ghcr.io on pushes to `main` only.
- `audit.yml`: `cargo audit` weekly and when `Cargo.toml` or `Cargo.lock`
  change on `main`. Ignored advisories, each with a reason, are in
  `.cargo/audit.toml`.

## Layout

- `crates/`: one crate per module.
  - `eventindex-core`: the `eventindex` orchestrator binary, config loading
    (`eventindex.toml`) and the feature-flagged module loader.
  - `api-gateway`: the `eventindex-api` binary (axum). Routes in `src/router.rs`,
    handlers in `src/handlers.rs` and `src/analytics_handlers.rs`, demo dataset
    in `src/portfolio.rs`. Authentication (`src/auth.rs`: `Authenticator`, `StaticTokens`,
    `SessionStore`) and CORS are applied by `ApiSecurity` in `src/router.rs`.
  - `mcp-server` (package `eventindex-mcp`): stdio MCP server on `rmcp`. All
    tools are in `src/lib.rs`; protocol tests in `tests/mcp_protocol.rs`.
  - `compliance-router`: policy graph (`src/policy.rs`) and pre-trade checker
    (`src/checker.rs`).
  - `fpa`: Monte Carlo budget-at-risk (`src/monte_carlo.rs`) and hedge optimiser.
  - `analytics`: implied probability, heatmaps, OHLCV/TWAP/VWAP; DuckDB store
    behind the `duckdb-backend` feature.
  - `venue-gateway`: venue adapter trait and simulated FIX/REST adapters,
    order router with its own checks.
  - `market-engine`, `oracle`, `audit`, `eqc`, `data-engine`, `reporting`,
    `liquidity`, `mm-capital`, `rwa-insurance`, `messaging`, `shared`,
    `broker-api`, `enterprise-pilots`: libraries; see
    `documentation/docs/architecture/modules.md`.
  - `integration-tests`: cross-crate tests and benches.
- `sdk/python/`: `eventindex-client` (typed REST client, DuckDB/Parquet export)
  and its tests, including the OpenAPI contract test.
- `openapi/eventindex.openapi.yaml`: OpenAPI 3.1 spec for `eventindex-api`.
- `mcp/`: MCP registry manifest (`server.json`) and client setup notes.
- `examples/`: MCP clients (MCP SDK, LangChain, OpenAI Agents) and a Python
  treasury report.
- `docs/`: design notes. `documentation/`: the MkDocs site.
- `.claude-plugin/`, `.mcp.json`, `skills/`, `commands/`: the Claude Code and
  Codex plugin for people using EventIndex (user setup is in
  `documentation/docs/integrations/agent-harnesses.md`).
  `python3 scripts/check-plugin.py` checks them in CI. If you change an MCP
  tool's inputs or outputs, update the skills that call it.

## Conventions

- Errors: `thiserror` in library crates, `anyhow::Result` in binaries.
- Logging: `tracing`; `RUST_LOG=debug` for more. `eventindex-mcp` logs to
  stderr only, because stdout carries the MCP protocol.
- Jurisdictions are ISO 3166-1 alpha-2 codes (`GB`, not `UK`).
- If you change a REST endpoint, update `openapi/eventindex.openapi.yaml`; the
  contract test in `sdk/python/tests/test_openapi_contract.py` fails if the
  router and the spec drift.
- If you add or change an MCP tool, keep it read-only, and update the tool
  tables in `README.md` and `documentation/docs/integrations/mcp.md` and the
  tests in `crates/mcp-server/tests`.
- Compliance logic changes need tests. New tests must not need network access,
  a database or a real venue.
- Wording: this is risk-management software for hedgers. Use "event-risk",
  "timing-risk transfer", "hedge"; do not add betting, gaming or wagering
  language or surfaces (see "Positioning" in `README.md`).

## Do not touch

- `.github/workflows/ci.yml` `docker` job and the `Dockerfile` publishing
  setup, unless the issue is about them; they push images with maintainer
  credentials.
- `.cargo/audit.toml`: do not add ignores without a written reason and an
  issue to remove them.
- Default compliance policy values in `crates/compliance-router/src/policy.rs`,
  unless the issue asks for it; they are referenced by tests, docs and
  screenshots.
- `docs/assets/screenshots/`: regenerated by `scripts/screenshots`, not by hand.
- `Cargo.lock` beyond what your change needs.

## Picking work

- Issues labelled [`agent-ready`](https://github.com/esploro-group/eventindex/issues?q=is%3Aissue+is%3Aopen+label%3Aagent-ready)
  name the files involved and list "Done when" criteria.
- All open work is on the roadmap board: https://github.com/orgs/esploro-group/projects/1
- Comment on the issue to claim it, keep the pull request to one issue, and
  link it with `Fixes #N`.
- See `CONTRIBUTING.md` for the pull request flow.
