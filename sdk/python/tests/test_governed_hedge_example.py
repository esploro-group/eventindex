"""Unit tests for `examples/python/governed_hedge.py` using a local stub gate."""

from __future__ import annotations

import importlib.util
import json
import socket
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

from eventindex_client import EventIndexError
from eventindex_client.models import MarketSnapshot, OrderAck

REPO_ROOT = Path(__file__).resolve().parents[3]
EXAMPLE_PATH = REPO_ROOT / "examples" / "python" / "governed_hedge.py"


def _load_example():
    spec = importlib.util.spec_from_file_location("governed_hedge", EXAMPLE_PATH)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class _FakeClient:
    def __init__(self, last_price: float | None = 0.63) -> None:
        self.last_price = last_price
        self.submitted: list[dict[str, Any]] = []
        self.market_lookups: list[str] = []

    def get_market(self, surface_id: str) -> MarketSnapshot:
        self.market_lookups.append(surface_id)
        return MarketSnapshot(
            surface_id=surface_id,
            best_bid=0.62,
            best_ask=0.65,
            last_price=self.last_price,
            volume_24h=1000,
            implied_probability=self.last_price,
            timestamp=None,
        )

    def submit_order(
        self,
        hedger_id: str,
        surface_id: str,
        side: str,
        quantity: int,
        *,
        price: float | None = None,
        time_in_force: str = "GTC",
        routing: str | dict[str, Any] = "InternalOnly",
    ) -> OrderAck:
        self.submitted.append(
            {
                "hedger_id": hedger_id,
                "surface_id": surface_id,
                "side": side,
                "quantity": quantity,
                "price": price,
                "time_in_force": time_in_force,
                "routing": routing,
            }
        )
        return OrderAck(
            order_id="ORD-001",
            status="Accepted",
            filled_quantity=0,
            average_price=price,
            message=None,
            timestamp=None,
        )


class _RejectingClient(_FakeClient):
    def submit_order(self, *args: Any, **kwargs: Any) -> OrderAck:
        super().submit_order(*args, **kwargs)
        raise EventIndexError(
            "Order rejected by compliance: Position limit exceeded", status=422
        )


class _StubGate:
    def __init__(self, status: int, response: dict[str, Any]) -> None:
        self.status = status
        self.response = response
        self.requests: list[tuple[str, dict[str, str], dict[str, Any]]] = []
        outer = self

        class Handler(BaseHTTPRequestHandler):
            def do_POST(self) -> None:  # noqa: N802
                length = int(self.headers.get("Content-Length", "0"))
                raw = self.rfile.read(length).decode("utf-8")
                body = json.loads(raw) if raw else {}
                outer.requests.append((self.path, dict(self.headers.items()), body))
                payload = json.dumps(outer.response).encode("utf-8")
                self.send_response(outer.status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

            def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
                return

        self._server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self._thread = threading.Thread(target=self._server.serve_forever, daemon=True)

    @property
    def url(self) -> str:
        host, port = self._server.server_address
        return f"http://{host}:{port}"

    def __enter__(self) -> "_StubGate":
        self._thread.start()
        return self

    def __exit__(self, *args: Any) -> None:
        self._server.shutdown()
        self._server.server_close()


def _closed_url() -> str:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    return f"http://127.0.0.1:{port}"


def test_allow_submits_limit_order_once():
    mod = _load_example()
    client = _FakeClient()
    with _StubGate(200, {"decision": "allow", "audit_id": "aud-1"}) as gate:
        code, ack = mod.submit_governed_order(
            client,
            gate.url,
            hedger_id="HEDGE-PHARMA-001",
            surface_id="FDA-APPROVAL-XYZ",
            side="Buy",
            quantity=100,
            price=0.64,
            actor_id="llm:treasury-bot",
        )
    assert code == 0
    assert ack is not None and ack.order_id == "ORD-001"
    assert len(client.submitted) == 1
    assert len(gate.requests) == 1
    path, headers, body = gate.requests[0]
    assert path == "/gate/tool-call"
    assert headers.get("X-Actor-Id") == "llm:treasury-bot"
    assert body["tool_name"] == "eventindex.submit_order"
    assert body["tool_input"]["notional_usd"] == 64.0


def test_allow_but_rejected_by_api_fails_closed(capsys):
    mod = _load_example()
    client = _RejectingClient()
    with _StubGate(200, {"decision": "allow", "audit_id": "aud-1"}) as gate:
        code, ack = mod.submit_governed_order(
            client,
            gate.url,
            hedger_id="HEDGE-PHARMA-001",
            surface_id="FDA-APPROVAL-XYZ",
            side="Buy",
            quantity=100,
            price=0.64,
        )
    assert code == 1
    assert ack is None
    assert len(client.submitted) == 1
    assert "Position limit exceeded" in capsys.readouterr().err


def test_allow_market_order_uses_last_price_from_get_market():
    mod = _load_example()
    client = _FakeClient(last_price=0.50)
    with _StubGate(200, {"decision": "allow"}) as gate:
        code, ack = mod.submit_governed_order(
            client,
            gate.url,
            hedger_id="HEDGE-PHARMA-001",
            surface_id="FDA-APPROVAL-XYZ",
            side="Buy",
            quantity=200,
            price=None,
        )
    assert code == 0
    assert ack is not None
    assert client.market_lookups == ["FDA-APPROVAL-XYZ"]
    assert len(client.submitted) == 1
    assert gate.requests[0][2]["tool_input"]["notional_usd"] == 100.0


def test_requires_human_approval_never_submits(capsys):
    mod = _load_example()
    client = _FakeClient()
    with _StubGate(
        200,
        {"decision": "requires_human_approval", "request_id": "req-42", "audit_id": "aud-2"},
    ) as gate:
        code, ack = mod.submit_governed_order(
            client,
            gate.url,
            hedger_id="HEDGE-PHARMA-001",
            surface_id="FDA-APPROVAL-XYZ",
            side="Buy",
            quantity=50000,
            price=0.64,
        )
    out = capsys.readouterr().out
    assert code == 2
    assert ack is None
    assert client.submitted == []
    assert "req-42" in out
    assert "closegate-engine toolgate approve req-42" in out


def test_deny_never_submits():
    mod = _load_example()
    client = _FakeClient()
    with _StubGate(200, {"decision": "deny", "reason": "exceeds limit"}) as gate:
        code, ack = mod.submit_governed_order(
            client,
            gate.url,
            hedger_id="HEDGE-PHARMA-001",
            surface_id="FDA-APPROVAL-XYZ",
            side="Buy",
            quantity=50000,
            price=0.64,
        )
    assert code == 1
    assert ack is None
    assert client.submitted == []


def test_unreachable_gate_fails_closed_and_never_submits():
    mod = _load_example()
    client = _FakeClient()
    code, ack = mod.submit_governed_order(
        client,
        _closed_url(),
        hedger_id="HEDGE-PHARMA-001",
        surface_id="FDA-APPROVAL-XYZ",
        side="Buy",
        quantity=100,
        price=0.64,
        gate_timeout=0.5,
    )
    assert code == 1
    assert ack is None
    assert client.submitted == []
