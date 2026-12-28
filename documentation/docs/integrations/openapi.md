# OpenAPI

The REST API served by `eventindex-api` is described in
[`openapi/eventindex.openapi.yaml`](https://github.com/esploro-group/eventindex/blob/main/openapi/eventindex.openapi.yaml)
(OpenAPI 3.1).

- Every route registered in `crates/api-gateway/src/router.rs` appears in the
  spec, and vice versa; `sdk/python/tests/test_openapi_contract.py` fails if they drift.
- Generate clients in other languages with any OpenAPI 3.1 generator, for example
  `npx @openapitools/openapi-generator-cli generate -i openapi/eventindex.openapi.yaml -g typescript-fetch -o client-ts`.
- Validate locally:

```bash
uv run --with openapi-spec-validator openapi-spec-validator openapi/eventindex.openapi.yaml
```

Behaviour worth knowing:

- Responses use a `{ "success", "data" | "error", "timestamp" }` envelope.
- Handler errors currently return HTTP 404 regardless of cause.
- `POST /api/v1/portfolio/{hedger_id}/orders` runs the compliance router's
  pre-trade check: `202 Accepted` with an order id and the check's result if
  it passes, `422` with the violations if it does not, `404` for an unknown
  hedger or surface. It does not route the order anywhere.
