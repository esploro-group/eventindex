"""Typed Python client for the EventIndex terminal REST API."""

from .client import DEFAULT_BASE_URL, EventIndexClient, EventIndexError
from .models import (
    MarketSnapshot,
    OrderAck,
    PortfolioSummary,
    Surface,
    SurfacePosition,
    UnhedgedExposure,
)

__all__ = [
    "DEFAULT_BASE_URL",
    "EventIndexClient",
    "EventIndexError",
    "MarketSnapshot",
    "OrderAck",
    "PortfolioSummary",
    "Surface",
    "SurfacePosition",
    "UnhedgedExposure",
]
__version__ = "0.1.0"
