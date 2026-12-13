"""Locate the eventindex-mcp binary for the examples."""

from __future__ import annotations

import os
import shutil
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]


def mcp_binary() -> str:
    env = os.environ.get("EVENTINDEX_MCP_BIN")
    if env:
        return env
    on_path = shutil.which("eventindex-mcp")
    if on_path:
        return on_path
    target = Path(os.environ.get("CARGO_TARGET_DIR", REPO_ROOT / "target"))
    for profile in ("release", "debug"):
        candidate = target / profile / "eventindex-mcp"
        if candidate.exists():
            return str(candidate)
    raise SystemExit(
        "eventindex-mcp not found. Build it with `cargo build -p eventindex-mcp` "
        "or set EVENTINDEX_MCP_BIN."
    )


def field(obj: object, snake: str, camel: str):
    """Read an MCP result field across SDK versions.

    The MCP Python SDK 1.x exposes camelCase attributes (``structuredContent``);
    2.x uses snake_case (``structured_content``).
    """
    if hasattr(obj, snake):
        return getattr(obj, snake)
    return getattr(obj, camel)


def structured(result: object) -> dict:
    """Structured JSON content of a ``CallToolResult``."""
    return field(result, "structured_content", "structuredContent")
