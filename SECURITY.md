# Security policy

## Reporting a vulnerability

Please **do not** open a public GitHub issue for security problems.

Email **hello@esploro.group** with:

- a description of the issue and its impact,
- steps to reproduce (a minimal proof of concept is ideal),
- the commit or version you tested against.

We aim to acknowledge reports within 5 business days and to agree a fix and
disclosure timeline with you after triage. Please give us a reasonable window
to ship a fix before publishing details.

## Supported versions

EventIndex is pre-1.0. Security fixes land on `main`; there are no maintained
release branches yet.

## Scope notes

EventIndex is infrastructure software. Some things it deliberately does not
do, which matter when you deploy it:

| Area | Current state | What you should do |
|---|---|---|
| REST API (`eventindex-api`) | Binds to `127.0.0.1` by default. Serves an in-memory demo dataset. Order endpoints acknowledge requests but do not route to any venue. The session/RBAC layer in `crates/api-gateway/src/auth.rs` is not wired into the demo router. | Do not expose it to untrusted networks. Put it behind your own authenticating reverse proxy with TLS. |
| MCP server (`eventindex-mcp`) | stdio only, every tool is read-only or a pure computation. No network listener. | Treat tool output as decision support, not as an approval. |
| Keys | The orchestrator generates Ed25519 keys in-process unless `[crypto].key_derivation_seed` is set in `eventindex.toml`. | Use hardware-backed or managed key storage for anything beyond local development. Never commit seeds. |
| `eventindex.toml` / `.env.example` | Development defaults only. | Review every value before deployment. |

Compliance logic in `crates/compliance-router` encodes example policies
(blocked taxonomies, jurisdiction rules, position limits). It is not legal
advice and has not been reviewed or approved by any regulator.
