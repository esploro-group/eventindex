# Authentication

`eventindex-api` can require an API key on every route except `/health`.
Without one it runs unauthenticated, and then it only binds loopback
addresses.

| `--auth` | Who can call it | Network binds |
|---|---|---|
| `none` (default with no key set) | Anyone who can reach the port | Loopback only, unless `--insecure-allow-no-auth` |
| `static-token` (default when a key is set) | Holders of a configured API key | Any address |
| `demo` | Anyone: the four demo tokens are published in the source | Loopback only, unless `--insecure-allow-no-auth` |

`--auth` can also be set with `EVENTINDEX_API_AUTH`. `--auth none` or
`--auth demo` together with a configured key is a start-up error, so a key is
never silently ignored.

## Turning it on

The quickest way is one key in the environment:

```bash
export EVENTINDEX_API_TOKEN=$(openssl rand -hex 32)
eventindex-api --host 0.0.0.0          # static-token is chosen automatically

curl -s localhost:8080/health          # open
curl -s -H "Authorization: Bearer $EVENTINDEX_API_TOKEN" \
  localhost:8080/api/v1/portfolio/HEDGE-PHARMA-001/summary
```

The `EVENTINDEX_API_TOKEN` key has the `CFO` role for every hedger. It is
read from the environment only, so it does not show up in the process list or
in `--help`.

For several keys, or keys with narrower roles, use a token file
(`--token-file` or `EVENTINDEX_API_TOKEN_FILE`):

```toml
# tokens.toml: keep it readable by the server's user only.
[[token]]
user_id = "treasury@example.com"
role = "treasury"                 # cfo, cro, treasury, fp_analyst, compliance, observer
hedger_id = "HEDGE-PHARMA-001"    # omit for every hedger
token = "<at least 32 characters>"

[[token]]
user_id = "dashboard"
role = "observer"
# Store the SHA-256 of the key instead of the key itself:
#   printf %s "$KEY" | sha256sum
token_sha256 = "<64 hex digits>"
```

```bash
eventindex-api --host 0.0.0.0 --token-file tokens.toml
```

Each entry has exactly one of `token` and `token_sha256`. Keys shorter than
32 characters, duplicate keys, unknown roles and unknown fields are start-up
errors. `EVENTINDEX_API_TOKEN` and `--token-file` can be combined.

## What the server checks

Callers send `Authorization: Bearer <key>`.

| Route | Needs |
|---|---|
| `GET /health` | Nothing |
| `/api/v1/portfolio/{hedger_id}/...` (reads) | Any role, with a key for that hedger or for every hedger |
| `POST /api/v1/portfolio/{hedger_id}/orders`, `DELETE .../orders/{order_id}` | `cfo` or `treasury`, with a key for that hedger or for every hedger |
| Everything else (`/api/v1/hedgers`, surfaces, market data, analytics) | Any valid key |

- A missing, unknown or expired key gets `401` with `WWW-Authenticate: Bearer`.
- A valid key whose role or hedger does not allow the request gets `403`.
- Authentication runs before the handler, so an unauthenticated caller cannot
  tell an unknown hedger (`404`) from a known one.

Both errors use the API's envelope with a `code`:

```json
{ "success": false, "code": "UNAUTHORIZED", "error": "invalid or expired token", "timestamp": "..." }
```

The server keeps only the SHA-256 digest of each key, compares digests in
constant time, and never logs keys; at start-up it logs the number of keys
and their roles.

## Binding to a network address

Without real authentication (`--auth none` or `--auth demo`) the server
refuses to start on any address that is not loopback:

```text
$ eventindex-api --host 0.0.0.0
Error: refusing to serve the API without authentication on 0.0.0.0:8080, which is not a loopback address. ...
```

If another layer (an authenticating reverse proxy, a private network you
control) already authenticates every request, pass
`--insecure-allow-no-auth` (or set `EVENTINDEX_API_INSECURE_ALLOW_NO_AUTH=true`).
The server logs a warning when it starts this way.

## CORS

By default the server sends no CORS headers, so browsers block calls from
other origins. To allow a browser app, list its origins:

```bash
eventindex-api --cors-origin https://terminal.example.com --cors-origin http://localhost:3000
# or EVENTINDEX_API_CORS_ORIGINS=https://terminal.example.com,http://localhost:3000
```

Allowed origins may use `GET`, `POST` and `DELETE` with the `Authorization`
and `Content-Type` headers. `*`, paths and wildcards in host names are
refused.

## Clients

The Python SDK sends a key with `EventIndexClient(url, token=...)`, or reads
`EVENTINDEX_API_TOKEN` when `token` is not given. See
[Python SDK & DuckDB](../integrations/python.md).

## Embedding the router

The `api-gateway` crate exposes the same pieces for services that embed the
router:

- `ApiSecurity`: the authenticator and CORS origins, passed to
  `create_combined_router_with` (or `create_router_with`,
  `create_analytics_router_with`). The routers built by `create_router`,
  `create_analytics_router` and `create_combined_router` have no
  authentication and no CORS origins.
- `auth::Authenticator`: turns a bearer token into a `Session` (user, role,
  optional hedger). `StaticTokens` (API keys) and `SessionStore` (expiring
  in-memory sessions, empty unless `SessionStore::with_demo_sessions()`)
  implement it. Another identity source, such as OIDC access tokens, plugs
  in by implementing the same trait.
- `auth::PermissionRequirement`: the role and hedger checks
  (`any_authenticated`, `portfolio_view`, `trading`, `routing_control`,
  `compliance_view`).
- `check_bind`: the loopback-only rule used by the binary.

Tokens are opaque strings, not JWTs. There are no login or logout endpoints,
and no rate limits.

## MCP server

`eventindex-mcp` speaks MCP over stdio to the client that launched it and has
no network listener, so there is nothing to authenticate. All of its tools are
read-only or pure computations.
