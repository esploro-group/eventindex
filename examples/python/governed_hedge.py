"""Ask closegate's tool-call gate before submitting a hedge order to eventindex-api.

    export CLOSEGATE_TOOL_GATE_MAP=$PWD/examples/python/closegate-tool-gate.yaml
    closegate-engine mcp serve --transport http --port 8001 &
    cargo run --locked --bin eventindex-api &
    CLOSEGATE_GATE_URL=http://127.0.0.1:8001 python examples/python/governed_hedge.py

Exit codes:
    0 - gate allowed the call and the order was submitted
    1 - gate denied the call, was unreachable, or returned an invalid response (fail closed),
        or eventindex-api rejected the order (for example, its compliance check)
    2 - gate requires human approval (prints the request id and approve command)
"""

from __future__ import annotations

import json
import os
import sys
import urllib.error
import urllib.request
from typing import Any

from eventindex_client import EventIndexClient, EventIndexError
from eventindex_client.models import OrderAck, OrderSide, TimeInForce

DEFAULT_API_URL = "http://127.0.0.1:8080"
DEFAULT_GATE_URL = "http://127.0.0.1:8001"
DEFAULT_ACTOR_ID = "llm:treasury-agent"
DEFAULT_HEDGER = "HEDGE-PHARMA-001"
DEFAULT_SURFACE = "FDA-APPROVAL-XYZ"


def ask_gate(
    gate_url: str,
    tool_input: dict[str, Any],
    *,
    actor_id: str = DEFAULT_ACTOR_ID,
    token: str | None = None,
    timeout: float = 10.0,
) -> dict[str, Any]:
    """POST `eventindex.submit_order` to closegate's `/gate/tool-call` endpoint."""
    payload = {
        "tool_name": "eventindex.submit_order",
        "tool_input": tool_input,
    }
    headers = {
        "Content-Type": "application/json",
        "Accept": "application/json",
        "X-Actor-Id": actor_id,
    }
    if token:
        headers["Authorization"] = f"Bearer {token}"

    req = urllib.request.Request(
        gate_url.rstrip("/") + "/gate/tool-call",
        data=json.dumps(payload).encode("utf-8"),
        method="POST",
        headers=headers,
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:  # noqa: S310
        answer = json.loads(resp.read().decode("utf-8"))
    if not isinstance(answer, dict):
        raise ValueError("gate response must be a JSON object")
    return answer


def resolve_reference_price(
    client: EventIndexClient, surface_id: str, price: float | None
) -> float:
    """Return the order price, or `last_price` from `get_market` for market orders."""
    if price is not None:
        return price
    snapshot = client.get_market(surface_id)
    if snapshot.last_price is None:
        raise ValueError(f"cannot compute notional_usd: no last_price for {surface_id}")
    return snapshot.last_price


def submit_governed_order(
    client: EventIndexClient,
    gate_url: str,
    *,
    hedger_id: str,
    surface_id: str,
    side: OrderSide,
    quantity: int,
    price: float | None = None,
    time_in_force: TimeInForce = "GTC",
    routing: str | dict[str, Any] = "InternalOnly",
    actor_id: str = DEFAULT_ACTOR_ID,
    gate_token: str | None = None,
    gate_timeout: float = 10.0,
) -> tuple[int, OrderAck | None]:
    """Check the closegate tool-call gate and submit the order only on `allow`."""
    try:
        ref_price = resolve_reference_price(client, surface_id, price)
    except Exception as exc:  # noqa: BLE001 - fail closed when notional cannot be computed
        print(f"failed to resolve order price: {exc}", file=sys.stderr)
        return 1, None

    notional_usd = round(quantity * ref_price, 6)
    tool_input: dict[str, Any] = {
        "hedger_id": hedger_id,
        "surface_id": surface_id,
        "side": side,
        "order_type": "Limit" if price is not None else "Market",
        "quantity": quantity,
        "price": price,
        "time_in_force": time_in_force,
        "routing": routing,
        "notional_usd": notional_usd,
    }

    try:
        answer = ask_gate(
            gate_url,
            tool_input,
            actor_id=actor_id,
            token=gate_token,
            timeout=gate_timeout,
        )
    except (urllib.error.URLError, urllib.error.HTTPError, ValueError, OSError) as exc:
        print(f"gate error (fail closed): {exc}", file=sys.stderr)
        return 1, None

    decision = answer.get("decision")
    if decision == "allow":
        try:
            ack = client.submit_order(
                hedger_id,
                surface_id,
                side,
                quantity,
                price=price,
                time_in_force=time_in_force,
                routing=routing,
            )
        except EventIndexError as exc:
            print(f"order rejected by eventindex-api: {exc}", file=sys.stderr)
            return 1, None
        print(f"order submitted: {ack.order_id} ({ack.status})")
        return 0, ack

    if decision == "requires_human_approval":
        request_id = answer.get("request_id") or "<missing-request-id>"
        print(f"approval required: request_id={request_id}")
        print(
            "approve with: "
            f'CLOSEGATE_ACTOR_ID=human:<approver> closegate-engine toolgate approve {request_id} --rationale "<why>"'
        )
        return 2, None

    if decision == "deny":
        reason = answer.get("reason") or answer.get("clause") or "denied by policy"
        print(f"order denied by gate: {reason}", file=sys.stderr)
        return 1, None

    print(f"unexpected gate decision {decision!r} (fail closed)", file=sys.stderr)
    return 1, None


def main() -> int:
    api_url = os.environ.get("EVENTINDEX_API_URL", DEFAULT_API_URL)
    gate_url = os.environ.get("CLOSEGATE_GATE_URL", DEFAULT_GATE_URL)
    actor_id = os.environ.get("CLOSEGATE_ACTOR_ID", DEFAULT_ACTOR_ID)
    gate_token = os.environ.get("CLOSEGATE_GATE_TOKEN") or None
    hedger_id = os.environ.get("EVENTINDEX_HEDGER_ID", DEFAULT_HEDGER)
    surface_id = os.environ.get("EVENTINDEX_SURFACE_ID", DEFAULT_SURFACE)
    side: OrderSide = "Sell" if os.environ.get("EVENTINDEX_ORDER_SIDE") == "Sell" else "Buy"
    quantity = int(os.environ.get("EVENTINDEX_ORDER_QTY", "10000"))
    raw_price = os.environ.get("EVENTINDEX_ORDER_PRICE")
    price = float(raw_price) if raw_price else 0.64

    client = EventIndexClient(api_url)
    code, _ = submit_governed_order(
        client,
        gate_url,
        hedger_id=hedger_id,
        surface_id=surface_id,
        side=side,
        quantity=quantity,
        price=price,
        actor_id=actor_id,
        gate_token=gate_token,
    )
    return code


if __name__ == "__main__":
    raise SystemExit(main())
