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
| REST API (`eventindex-api`) | Serves an in-memory demo dataset. Order endpoints acknowledge requests but do not route to any venue. With an API key (`EVENTINDEX_API_TOKEN` or `--token-file`), every route except `/health` needs `Authorization: Bearer <key>` and order routes need the CFO or Treasury role; keys are kept as SHA-256 digests, compared in constant time and never logged. Without a key it serves every route to anyone, and refuses to bind a non-loopback address unless `--insecure-allow-no-auth` is passed. The container image requires a key. No CORS origins are allowed unless listed with `--cors-origin`. It serves plain HTTP. See `documentation/docs/api/authentication.md`. | Set an API key of at least 32 random characters before exposing it, give each caller the narrowest role and hedger that works, and terminate TLS in front of it. Do not use `--auth demo` or `--insecure-allow-no-auth` on a network you do not control. |
| MCP server (`eventindex-mcp`) | stdio only, every tool is read-only or a pure computation. No network listener. | Treat tool output as decision support, not as an approval. |
| Keys | The orchestrator keeps one Ed25519 signing key per domain in `[crypto].keystore_path` (`<domain>.key`, mode `0600`) and refuses to start if a key file is readable by the group or others, cannot be parsed, or is missing while its public keys exist. `eventindex keys rotate` keeps retired public keys, verify-only, so earlier records still verify; `eventindex keys export-public` writes public keys only. Private keys are never logged. A deterministic seed (`EVENTINDEX_KEY_DERIVATION_SEED`, or the deprecated `[crypto].key_derivation_seed`) is for tests only. See `documentation/docs/getting-started/configuration.md`. | Keep the keystore directory on encrypted storage readable only by the service account, back it up, and never commit it or a seed. Use hardware-backed or managed key storage for anything beyond local development; it is not implemented yet. |
| `eventindex.toml` / `.env.example` | Development defaults only. | Review every value before deployment. |

Compliance logic in `crates/compliance-router` encodes example policies
(blocked taxonomies, jurisdiction rules, position limits). It is not legal
advice and has not been reviewed or approved by any regulator.
