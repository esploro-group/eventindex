"""Pull a hedger's book from eventindex-api and analyse it in DuckDB.

    cargo run -p api-gateway --bin eventindex-api &      # serves on 127.0.0.1:8080
    uv run --with ./sdk/python --with duckdb examples/python/treasury_report.py
"""

from __future__ import annotations

import os
import sys

from eventindex_client import EventIndexClient
from eventindex_client.export import to_duckdb, to_parquet

client = EventIndexClient(os.environ.get("EVENTINDEX_API_URL", "http://127.0.0.1:8080"))
hedger = sys.argv[1] if len(sys.argv) > 1 else "HEDGE-PHARMA-001"

summary = client.get_portfolio_summary(hedger)
print(f"{summary.hedger_id}: {summary.total_positions} positions, "
      f"notional {summary.total_notional:,.0f}, "
      f"probability-weighted unhedged exposure {summary.unhedged_value:,.0f}")

con = to_duckdb(client, hedger_ids=[hedger])
print("\nUnhedged exposures by priority (DuckDB):")
con.sql("""
    SELECT priority, count(*) AS n,
           sum(estimated_impact)               AS gross_impact,
           sum(estimated_impact * probability) AS expected_impact
    FROM exposures GROUP BY priority ORDER BY expected_impact DESC
""").show()

out = os.environ.get("EVENTINDEX_EXPORT_DIR", "eventindex-export")
paths = to_parquet(client, out, hedger_ids=[hedger])
print("Parquet files:", ", ".join(str(p) for p in paths.values()))
