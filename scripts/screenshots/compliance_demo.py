"""Calls check_order_compliance and simulate_hedge_scenario over MCP and prints compact results.

Used by capture.sh for the README screenshot; also a runnable example.
"""

from __future__ import annotations

import asyncio
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "examples" / "mcp"))

from _binary import mcp_binary, structured  # noqa: E402
from mcp import ClientSession, StdioServerParameters  # noqa: E402
from mcp.client.stdio import stdio_client  # noqa: E402

BASE = {
    "hedger_id": "HEDGE-PHARMA-001",
    "jurisdiction": "US",
    "tier": "tier1",
    "surface_id": "FDA-APPROVAL-XYZ-2025",
    "taxonomy": "regulatory",
    "quantity": 1000,
    "notional_usd": 630000,
}

CASES = [
    ("US tier-1 treasury, regulatory surface", {"roles": ["treasury"]}),
    ("same order, requester is an executive", {"roles": ["executive"]}),
    ("same order, sports taxonomy", {"taxonomy": "sports"}),
    ("GB retail account", {"jurisdiction": "GB", "is_retail": True}),
    ("20,000 contracts (limit 10,000)", {"quantity": 20000}),
]


def decision(d: dict) -> str:
    dec = d["decision"]
    return dec if isinstance(dec, str) else next(iter(dec))


async def main() -> None:
    params = StdioServerParameters(command=mcp_binary(), args=[])
    async with stdio_client(params) as (read, write):
        async with ClientSession(read, write) as s:
            await s.initialize()
            print("check_order_compliance")
            for label, override in CASES:
                r = structured(await s.call_tool("check_order_compliance", {**BASE, **override}))
                why = r["violations"][0]["description"] if r["violations"] else (
                    r["required_attestations"][0]["attestation_type"] if r["required_attestations"] else
                    f"{len(r['warnings'])} disclosure warnings")
                print(f"  {label:<42} {decision(r):<20} {why}")

            sim = structured(await s.call_tool("simulate_hedge_scenario", {
                "base_revenue": 120_000_000, "base_costs": 95_000_000,
                "risk_events": [{
                    "name": "FDA approval slips one quarter", "probability": 0.35,
                    "impact_min": 2_000_000, "impact_mode": 5_000_000, "impact_max": 9_000_000,
                    "hedge_effectiveness": 0.8, "hedge_cost": 400_000,
                }],
                "num_simulations": 20000, "seed": 7,
            }))
            b, h = sim["base_case"], sim["hedged_case"]
            print("\nsimulate_hedge_scenario  (20,000 paths, seed 7)")
            print(f"  {'':<22}{'unhedged':>14}{'hedged':>14}")
            for key, label in [("expected_value", "expected margin"), ("percentile_5", "5th percentile"),
                               ("var_95", "VaR 95"), ("cvar_95", "CVaR 95"), ("std_deviation", "std deviation")]:
                print(f"  {label:<22}{b[key]:>14,.0f}{h[key]:>14,.0f}")
            print(f"  {'variance reduction':<22}{sim['variance_reduction']:>28.1%}")


if __name__ == "__main__":
    asyncio.run(main())
