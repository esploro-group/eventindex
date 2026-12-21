"""Typed views of EventIndex API payloads.

Field names match the JSON emitted by `crates/api-gateway` exactly.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime
from typing import Any, Literal, Mapping

SurfaceCategory = Literal[
    "Regulatory", "Macro", "Infrastructure", "Commodity", "Corporate", "Technology"
]
PositionStatus = Literal["Active", "PendingResolution", "Settled", "Suspended"]
ExposurePriority = Literal["Critical", "High", "Medium", "Low"]
OrderSide = Literal["Buy", "Sell"]
TimeInForce = Literal["GTC", "Day", "IOC", "FOK"]


def _dt(value: str | None) -> datetime | None:
    if not value:
        return None
    # Python < 3.11 does not accept 'Z' or nanosecond precision.
    value = value.replace("Z", "+00:00")
    if "." in value:
        head, _, tail = value.partition(".")
        frac, sign, tz = tail.partition("+") if "+" in tail else tail.partition("-")
        value = f"{head}.{frac[:6]}{sign}{tz}"
    return datetime.fromisoformat(value)


@dataclass(frozen=True)
class Surface:
    surface_id: str
    name: str
    category: SurfaceCategory
    status: PositionStatus
    expected_resolution: datetime | None

    @classmethod
    def from_json(cls, d: Mapping[str, Any]) -> "Surface":
        return cls(
            surface_id=d["surface_id"],
            name=d["name"],
            category=d["category"],
            status=d["status"],
            expected_resolution=_dt(d.get("expected_resolution")),
        )


@dataclass(frozen=True)
class MarketSnapshot:
    surface_id: str
    best_bid: float | None
    best_ask: float | None
    last_price: float | None
    volume_24h: int
    implied_probability: float | None
    timestamp: datetime | None

    @property
    def spread(self) -> float | None:
        if self.best_bid is None or self.best_ask is None:
            return None
        return round(self.best_ask - self.best_bid, 10)

    @classmethod
    def from_json(cls, d: Mapping[str, Any]) -> "MarketSnapshot":
        return cls(
            surface_id=d["surface_id"],
            best_bid=d.get("best_bid"),
            best_ask=d.get("best_ask"),
            last_price=d.get("last_price"),
            volume_24h=d.get("volume_24h", 0),
            implied_probability=d.get("implied_probability"),
            timestamp=_dt(d.get("timestamp")),
        )


@dataclass(frozen=True)
class PortfolioSummary:
    hedger_id: str
    total_positions: int
    total_notional: float
    total_pnl: float
    crr: float | None  # None when the hedger has no exposure to reduce
    unhedged_count: int
    unhedged_value: float

    @classmethod
    def from_json(cls, d: Mapping[str, Any]) -> "PortfolioSummary":
        return cls(**{k: d[k] for k in cls.__dataclass_fields__})


@dataclass(frozen=True)
class SurfacePosition:
    surface_id: str
    surface_name: str
    category: SurfaceCategory
    net_position: int
    notional_value: float
    average_price: float
    current_price: float
    unrealized_pnl: float
    realized_pnl: float
    hedge_ratio: float | None  # None when no exposure names this surface
    status: PositionStatus
    expected_resolution: datetime | None

    @classmethod
    def from_json(cls, d: Mapping[str, Any]) -> "SurfacePosition":
        data = {k: d[k] for k in cls.__dataclass_fields__ if k != "expected_resolution"}
        return cls(**data, expected_resolution=_dt(d.get("expected_resolution")))


@dataclass(frozen=True)
class UnhedgedExposure:
    exposure_id: str
    description: str
    category: SurfaceCategory
    estimated_impact: float
    probability: float
    risk_date: datetime | None
    recommended_surface: str | None
    priority: ExposurePriority

    @property
    def expected_impact(self) -> float:
        """Probability-weighted impact (estimated_impact x probability)."""
        return self.estimated_impact * self.probability

    @classmethod
    def from_json(cls, d: Mapping[str, Any]) -> "UnhedgedExposure":
        return cls(
            exposure_id=d["exposure_id"],
            description=d["description"],
            category=d["category"],
            estimated_impact=d["estimated_impact"],
            probability=d["probability"],
            risk_date=_dt(d.get("risk_date")),
            recommended_surface=d.get("recommended_surface"),
            priority=d["priority"],
        )


@dataclass(frozen=True)
class OrderAck:
    order_id: str
    status: str
    filled_quantity: int
    average_price: float | None
    message: str | None
    timestamp: datetime | None
    raw: Mapping[str, Any] = field(repr=False, default_factory=dict)

    @classmethod
    def from_json(cls, d: Mapping[str, Any]) -> "OrderAck":
        return cls(
            order_id=d["order_id"],
            status=d["status"],
            filled_quantity=d.get("filled_quantity", 0),
            average_price=d.get("average_price"),
            message=d.get("message"),
            timestamp=_dt(d.get("timestamp")),
            raw=d,
        )
