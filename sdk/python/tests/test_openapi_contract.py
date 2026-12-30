"""Keeps openapi/eventindex.openapi.yaml in sync with crates/api-gateway/src/router.rs."""

import re
from pathlib import Path

import pytest

yaml = pytest.importorskip("yaml")

ROOT = Path(__file__).resolve().parents[3]
ROUTE = re.compile(r'\.route\(\s*"([^"]+)",\s*(get|post|delete|put|patch)\(')


def router_routes() -> set[tuple[str, str]]:
    src = (ROOT / "crates/api-gateway/src/router.rs").read_text()
    out = set()
    for path, method in ROUTE.findall(src):
        out.add((re.sub(r":([a-z_]+)", r"{\1}", path), method))
    return out


def spec_routes() -> set[tuple[str, str]]:
    spec = yaml.safe_load((ROOT / "openapi/eventindex.openapi.yaml").read_text())
    return {
        (path, method)
        for path, item in spec["paths"].items()
        for method in item
        if method in {"get", "post", "delete", "put", "patch"}
    }


def test_every_route_is_documented_and_vice_versa():
    assert router_routes() == spec_routes()


def test_every_route_but_health_requires_the_bearer_scheme():
    spec = yaml.safe_load((ROOT / "openapi/eventindex.openapi.yaml").read_text())
    assert spec["components"]["securitySchemes"]["bearerAuth"] == {
        **spec["components"]["securitySchemes"]["bearerAuth"],
        "type": "http",
        "scheme": "bearer",
    }
    assert spec["security"] == [{"bearerAuth": []}]
    for path, item in spec["paths"].items():
        for method, op in item.items():
            if method not in {"get", "post", "delete", "put", "patch"}:
                continue
            if path == "/health":
                assert op["security"] == [], "health must stay open"
                continue
            assert "security" not in op, f"{method} {path} overrides security"
            assert "401" in op["responses"], f"{method} {path} lacks 401"
            if path.startswith("/api/v1/portfolio/{hedger_id}"):
                assert "403" in op["responses"], f"{method} {path} lacks 403"
