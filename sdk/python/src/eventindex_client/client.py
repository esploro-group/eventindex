"""Synchronous, dependency-free client for the EventIndex terminal REST API."""

from __future__ import annotations

import json
import os
import urllib.error
import urllib.parse
import urllib.request
from typing import Any, Mapping

from .models import (
    MarketSnapshot,
    OrderAck,
    OrderSide,
    PortfolioSummary,
    Surface,
    SurfacePosition,
    TimeInForce,
    UnhedgedExposure,
)

DEFAULT_BASE_URL = "http://127.0.0.1:8080"
TOKEN_ENV = "EVENTINDEX_API_TOKEN"


class EventIndexError(RuntimeError):
    """Raised when the API returns an error envelope or a non-2xx status."""

    def __init__(self, message: str, status: int | None = None, body: Any = None):
        super().__init__(message if status is None else f"HTTP {status}: {message}")
        self.status = status
        self.body = body


class EventIndexClient:
    """Client for `eventindex-api`.

    >>> client = EventIndexClient("http://127.0.0.1:8080")
    >>> client.health()["status"]
    'healthy'

    `token` is sent as `Authorization: Bearer <token>`. When it is not given,
    the `EVENTINDEX_API_TOKEN` environment variable is used if set. A server
    started with `--auth static-token` answers 401 without a valid token and
    403 when the token's role or hedger does not allow the request; both
    raise `EventIndexError` with that status.
    """

    def __init__(
        self,
        base_url: str = DEFAULT_BASE_URL,
        *,
        timeout: float = 10.0,
        token: str | None = None,
        user_agent: str = "eventindex-client-python/0.1",
    ) -> None:
        self.base_url = base_url.rstrip("/")
        self.timeout = timeout
        self._headers = {"Accept": "application/json", "User-Agent": user_agent}
        if token is None:
            token = os.environ.get(TOKEN_ENV) or None
        if token:
            self._headers["Authorization"] = f"Bearer {token}"

    # ------------------------------------------------------------------ core

    def _request(
        self,
        method: str,
        path: str,
        *,
        query: Mapping[str, Any] | None = None,
        body: Any = None,
    ) -> Any:
        url = self.base_url + path
        if query:
            clean = {k: v for k, v in query.items() if v is not None}
            if clean:
                url += "?" + urllib.parse.urlencode(clean)
        data = None
        headers = dict(self._headers)
        if body is not None:
            data = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        req = urllib.request.Request(url, data=data, method=method, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=self.timeout) as resp:
                payload = json.loads(resp.read() or b"null")
        except urllib.error.HTTPError as e:
            raw = e.read()
            try:
                payload = json.loads(raw)
                msg = payload.get("error") or str(payload)
            except (ValueError, AttributeError):
                payload, msg = raw.decode(errors="replace"), raw.decode(errors="replace")
            raise EventIndexError(msg, status=e.code, body=payload) from None
        except urllib.error.URLError as e:
            raise EventIndexError(f"cannot reach {self.base_url}: {e.reason}") from None
        return payload

    def _data(self, method: str, path: str, **kw: Any) -> Any:
        payload = self._request(method, path, **kw)
        if isinstance(payload, dict) and "success" in payload:
            if not payload["success"]:
                raise EventIndexError(payload.get("error", "request failed"), body=payload)
            return payload.get("data")
        return payload

    @staticmethod
    def _seg(value: str) -> str:
        return urllib.parse.quote(value, safe="")

    # ---------------------------------------------------------------- health

    def health(self) -> dict[str, Any]:
        return self._request("GET", "/health")

    # ------------------------------------------------------- surfaces/market

    def list_surfaces(self) -> list[Surface]:
        return [Surface.from_json(s) for s in self._data("GET", "/api/v1/surfaces")]

    def get_market(self, surface_id: str) -> MarketSnapshot:
        d = self._data("GET", f"/api/v1/surfaces/{self._seg(surface_id)}/market")
        return MarketSnapshot.from_json(d)

    # ------------------------------------------------------------- portfolio

    def list_hedgers(self) -> list[str]:
        return list(self._data("GET", "/api/v1/hedgers"))

    def get_portfolio(self, hedger_id: str) -> dict[str, Any]:
        """Full portfolio view (positions, CRR dashboard, exposures, routing controls)."""
        return self._data("GET", f"/api/v1/portfolio/{self._seg(hedger_id)}")

    def get_portfolio_summary(self, hedger_id: str) -> PortfolioSummary:
        d = self._data("GET", f"/api/v1/portfolio/{self._seg(hedger_id)}/summary")
        return PortfolioSummary.from_json(d)

    def get_crr(self, hedger_id: str) -> dict[str, Any]:
        return self._data("GET", f"/api/v1/portfolio/{self._seg(hedger_id)}/crr")

    def get_positions(self, hedger_id: str) -> list[SurfacePosition]:
        rows = self._data("GET", f"/api/v1/portfolio/{self._seg(hedger_id)}/positions")
        return [SurfacePosition.from_json(r) for r in rows]

    def get_exposures(self, hedger_id: str) -> list[UnhedgedExposure]:
        rows = self._data("GET", f"/api/v1/portfolio/{self._seg(hedger_id)}/exposures")
        return [UnhedgedExposure.from_json(r) for r in rows]

    def get_routing_controls(self, hedger_id: str) -> dict[str, Any]:
        return self._data("GET", f"/api/v1/portfolio/{self._seg(hedger_id)}/routing")

    def get_timeline(self, hedger_id: str) -> list[dict[str, Any]]:
        return self._data("GET", f"/api/v1/portfolio/{self._seg(hedger_id)}/timeline")

    # ---------------------------------------------------------------- orders

    def submit_order(
        self,
        hedger_id: str,
        surface_id: str,
        side: OrderSide,
        quantity: int,
        *,
        price: float | None = None,
        time_in_force: TimeInForce = "GTC",
        routing: str | dict[str, Any] = "InternalOnly",
    ) -> OrderAck:
        """Submit an order ticket. A limit order is sent when `price` is given.

        The reference server runs the compliance router's pre-trade check and
        acknowledges orders that pass, but does not route them to a venue. An
        unknown hedger or surface raises `EventIndexError` with status 404; an
        order the check rejects raises it with status 422, and the check's
        result is in `body["compliance"]`. On success the result is in
        `OrderAck.raw["compliance"]`.
        """
        body = {
            "surface_id": surface_id,
            "side": side,
            "order_type": "Limit" if price is not None else "Market",
            "quantity": quantity,
            "price": price,
            "time_in_force": time_in_force,
            "routing": routing,
        }
        d = self._data("POST", f"/api/v1/portfolio/{self._seg(hedger_id)}/orders", body=body)
        return OrderAck.from_json(d)

    def cancel_order(self, hedger_id: str, order_id: str) -> OrderAck:
        d = self._data(
            "DELETE",
            f"/api/v1/portfolio/{self._seg(hedger_id)}/orders/{self._seg(order_id)}",
        )
        return OrderAck.from_json(d)

    # ------------------------------------------------------------- analytics

    def analytics_stats(self) -> dict[str, Any]:
        return self._data("GET", "/api/v1/analytics/stats")

    def price_history(
        self, surface_id: str, *, start: str | None = None, end: str | None = None
    ) -> dict[str, Any]:
        return self._data(
            "GET",
            f"/api/v1/analytics/prices/{self._seg(surface_id)}",
            query={"from": start, "to": end},
        )

    def latest_price(self, surface_id: str) -> Any:
        return self._data("GET", f"/api/v1/analytics/prices/{self._seg(surface_id)}/latest")
