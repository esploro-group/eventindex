# Security policy

## Reporting a vulnerability

Please **do not** open a public GitHub issue for security problems.

Report vulnerabilities through either:

- **Email:** **hello@esploro.group**
- **GitHub private vulnerability reporting:** use **Security → Advisories → Report a vulnerability** in this repository.

Please include:

- a description of the issue and its impact,
- steps to reproduce (a minimal proof of concept is ideal),
- the commit or version you tested against.

### Response targets

These timelines are best-effort targets (not guarantees), grouped by [CVSS v4](https://www.first.org/cvss/v4.0/) severity:

| Severity (CVSS v4) | Acknowledgement | Triage | Fix or mitigation | Coordinated disclosure |
| --- | --- | --- | --- | --- |
| **Critical** (9.0–10.0) | 2 business days | 3 business days | 14 days | Upon fix release (up to 90 days) |
| **High** (7.0–8.9) | 5 business days | 5 business days | 30 days | Upon fix release (up to 90 days) |
| **Medium** (4.0–6.9) | 5 business days | 10 business days | 60 days | Next minor release (up to 90 days) |
| **Low** (0.1–3.9) | 5 business days | 15 business days | Best effort | Next planned release |

Security fixes land on `main` as normal commits, and the changelog records each one. With your permission, we credit you there by your GitHub handle. We agree the timing of any public details with you, following the coordinated disclosure targets above. Please give us a reasonable window to ship a fix before publishing details.

## Supported versions

EventIndex is pre-1.0. Security fixes land on `main`; there are no maintained release branches yet.

| Version | Supported | Until |
| --- | --- | --- |
| `main` (latest `0.x`) | Yes | Superseded by next release |
| Older `0.x` commits/tags | No | End of support on next release |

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
