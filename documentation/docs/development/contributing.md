# Contributing

Thanks for your interest in EventIndex. The project is **pre-1.0**; the
architecture is still settling, and that shapes how contributions are
reviewed. The canonical guide is
[`CONTRIBUTING.md`](https://github.com/esploro-group/eventindex/blob/main/CONTRIBUTING.md)
in the repository; this page summarises it.

## Ground rules

- **Small fixes** (docs, typos, lint, focused bug fixes with a test): open a
  pull request directly.
- **Anything larger** (new crates, new public APIs, changes to compliance or
  settlement semantics): open an issue first describing the use case and the
  smallest change that would satisfy it.
- **Keep the positioning.** EventIndex is event-risk hedging infrastructure
  for treasury and risk teams. Contributions that add sports, entertainment,
  gaming or other surfaces outside that scope will be declined.

## Development setup

You need a stable Rust toolchain (CI uses current stable) with `rustfmt` and
`clippy`, plus a C/C++ toolchain with `cmake`, `pkg-config` and the OpenSSL
headers, because DuckDB and Lua are built from source.

```bash
git clone https://github.com/esploro-group/eventindex
cd eventindex
cargo build --workspace
cargo test --workspace
```

The Python SDK (`sdk/python`) and the MCP examples use
[uv](https://docs.astral.sh/uv/).

## Before you open a pull request

Run the checks CI runs; the full list is in [Testing](testing.md):

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
```

- Add or update tests for behaviour changes. Compliance and settlement logic
  without tests will not be merged.
- If you add or change an MCP tool, update the tool tables in `README.md`
  and `documentation/docs/integrations/mcp.md` and the protocol tests in `crates/mcp-server/tests`.
- If you change a REST endpoint, update `openapi/eventindex.openapi.yaml`;
  the contract test in `sdk/python/tests/test_openapi_contract.py` fails if
  the router and the spec drift.
- Keep commits focused, with messages that explain why.

## Security issues

Do not open public issues for vulnerabilities. Email
[hello@esploro.group](mailto:hello@esploro.group); see
[`SECURITY.md`](https://github.com/esploro-group/eventindex/blob/main/SECURITY.md).

## Code of conduct

Participation is governed by
[`CODE_OF_CONDUCT.md`](https://github.com/esploro-group/eventindex/blob/main/CODE_OF_CONDUCT.md).

## Licence

By contributing you agree that your contributions are licensed under the
[MIT licence](https://github.com/esploro-group/eventindex/blob/main/LICENSE).
