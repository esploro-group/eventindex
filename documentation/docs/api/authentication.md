# Authentication

!!! warning "The terminal API is unauthenticated"
    `eventindex-api` does not check credentials on any route. It serves an
    in-memory demo dataset and is intended for local or demo use. It binds to
    `127.0.0.1` by default; if you expose it on a network, put it behind your
    own authenticating reverse proxy and tighten the permissive CORS policy.

There are no API keys, request signing, login/logout endpoints or rate limits
in the running server.

## What exists in the code

The `api-gateway` crate contains building blocks for authentication that are
**not wired into the router** that `eventindex-api` serves:

- `auth::SessionStore`: an in-memory map of bearer tokens to sessions (user,
  hedger id, `UserRole`, expiry).
- `auth::auth_middleware`: an axum middleware that reads
  `Authorization: Bearer <token>` and looks it up in a `SessionStore`.
- `auth::PermissionRequirement`: role checks (`any_authenticated`, `trading`,
  `routing_control`, `compliance_view`), optionally restricted to the caller's
  own hedger.
- `types::UserRole`: `CFO`, `CRO`, `Treasury`, `FPAnalyst`, `Compliance`, `Observer`.

These are a starting point for anyone embedding the router in their own
service; they are not a production identity system.

## MCP server

`eventindex-mcp` speaks MCP over stdio to the client that launched it and has
no network listener, so there is nothing to authenticate. All of its tools are
read-only or pure computations.
