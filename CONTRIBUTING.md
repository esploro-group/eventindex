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

## Finding and claiming work

- All open work is on the roadmap board:
  https://github.com/orgs/esploro-group/projects/1
- Issues labelled `good first issue` are small and self-contained. Issues
  labelled `agent-ready` name the files involved and list "Done when"
  criteria. `domain-review` issues ask for a check against regulation or
  market practice and need no code; `research` issues are open questions
  where a notebook, benchmark or write-up is a contribution.
- To claim an issue, comment on it saying you are working on it. If nobody
  has commented in the last two weeks, it is free. If you stop, say so on
  the issue.
- Keep a pull request to one issue and link it with `Fixes #N`.
- [AGENTS.md](AGENTS.md) lists the layout, the exact build and test commands,
  conventions and files not to touch, for people and coding agents alike.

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
