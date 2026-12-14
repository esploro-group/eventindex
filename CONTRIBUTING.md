# Contributing to EventIndex

Thanks for your interest. EventIndex is **pre-1.0**; the architecture is
still settling, and that shapes how contributions are reviewed.

## Ground rules

- **Small fixes** (docs, typos, lint, focused bug fixes with a test): open a
  pull request directly.
- **Anything larger** (new crates, new public APIs, changes to compliance or
  settlement semantics): open an issue first describing the use case and the
  smallest change that would satisfy it.
- **Keep the positioning.** EventIndex is event-risk hedging infrastructure
  for treasury and risk teams. Contributions that add betting, gaming,
  sports, entertainment or other surfaces listed under "Forbidden surfaces"
  in the README will be declined.

## Development setup

You need a stable Rust toolchain (1.89+; CI uses current stable) and a C/C++
toolchain with `cmake` (DuckDB and Lua are built from source).

```sh
git clone https://github.com/esploro-group/eventindex
cd eventindex
cargo build --workspace
cargo test --workspace
```

The Python SDK lives in `sdk/python` and uses [uv](https://docs.astral.sh/uv/):

```sh
cargo build -p api-gateway --bin eventindex-api
cd sdk/python && uv run --extra dev pytest
```

## Before you open a pull request

Run the same checks CI runs:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

- Add or update tests for behaviour changes. Compliance and settlement logic
  without tests will not be merged.
- If you add or change an MCP tool, update the tool tables in `README.md`
  and `documentation/docs/integrations/mcp.md` and the protocol tests in `crates/mcp-server/tests`.
- If you change a REST endpoint, update `openapi/eventindex.openapi.yaml`.
- Keep commits focused, with messages that explain why.

## Reporting security issues

See [SECURITY.md](SECURITY.md). Do not open public issues for vulnerabilities.

## Licence

By contributing you agree that your contributions are licensed under the
[MIT licence](LICENSE).
