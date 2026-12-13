"""Export portfolio data to DuckDB tables and Parquet files.

Requires the optional `duckdb` dependency: `pip install "eventindex-client[analytics]"`.
"""

from __future__ import annotations

import json
import tempfile
from dataclasses import asdict
from datetime import datetime
from pathlib import Path
from typing import TYPE_CHECKING, Any, Iterable

from .client import EventIndexClient

if TYPE_CHECKING:  # pragma: no cover
    import duckdb

TABLES = ("surfaces", "market_snapshots", "positions", "exposures")


def _rows(items: Iterable[Any], **extra: Any) -> list[dict[str, Any]]:
    out = []
    for item in items:
        row = asdict(item)
        row.pop("raw", None)
        row.update(extra)
        out.append(row)
    return out


def _json_default(value: Any) -> Any:
    if isinstance(value, datetime):
        return value.isoformat()
    raise TypeError(f"not JSON serialisable: {type(value)!r}")


def snapshot(client: EventIndexClient, hedger_ids: Iterable[str] | None = None) -> dict[str, list[dict[str, Any]]]:
    """Pull surfaces, market snapshots, positions and exposures into plain rows."""
    surfaces = client.list_surfaces()
    markets = []
    for s in surfaces:
        try:
            markets.append(client.get_market(s.surface_id))
        except Exception:  # surfaces without a live quote
            continue
    hedgers = list(hedger_ids) if hedger_ids is not None else client.list_hedgers()
    positions: list[dict[str, Any]] = []
    exposures: list[dict[str, Any]] = []
    for h in hedgers:
        positions += _rows(client.get_positions(h), hedger_id=h)
        exposures += _rows(client.get_exposures(h), hedger_id=h)
    return {
        "surfaces": _rows(surfaces),
        "market_snapshots": _rows(markets),
        "positions": positions,
        "exposures": exposures,
    }


def to_duckdb(
    client: EventIndexClient,
    database: "str | Path | duckdb.DuckDBPyConnection" = ":memory:",
    *,
    hedger_ids: Iterable[str] | None = None,
) -> "duckdb.DuckDBPyConnection":
    """Load a snapshot into DuckDB tables (replacing existing ones) and return the connection."""
    import duckdb

    con = database if isinstance(database, duckdb.DuckDBPyConnection) else duckdb.connect(str(database))
    data = snapshot(client, hedger_ids)
    with tempfile.TemporaryDirectory() as tmp:
        for table, rows in data.items():
            con.execute(f"DROP TABLE IF EXISTS {table}")
            if not rows:
                continue
            path = Path(tmp) / f"{table}.ndjson"
            with path.open("w") as fh:
                for row in rows:
                    fh.write(json.dumps(row, default=_json_default) + "\n")
            con.execute(
                f"CREATE TABLE {table} AS SELECT * FROM read_json_auto(?, format='newline_delimited')",
                [str(path)],
            )
    return con


def to_parquet(
    client: EventIndexClient,
    out_dir: str | Path,
    *,
    hedger_ids: Iterable[str] | None = None,
) -> dict[str, Path]:
    """Write one Parquet file per table into `out_dir`. Returns table -> path."""
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    con = to_duckdb(client, hedger_ids=hedger_ids)
    written: dict[str, Path] = {}
    for (table,) in con.execute("SELECT table_name FROM information_schema.tables ORDER BY 1").fetchall():
        path = out / f"{table}.parquet"
        con.execute(f"COPY {table} TO '{path.as_posix()}' (FORMAT PARQUET)")
        written[table] = path
    return written
