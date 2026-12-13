"""Protocol smoke test using the official MCP Python SDK (no LLM, no API key).

    uv run --with mcp examples/mcp/smoke.py
"""

from __future__ import annotations

import asyncio
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

from _binary import field, mcp_binary, structured  # noqa: E402
from mcp import ClientSession, StdioServerParameters  # noqa: E402
from mcp.client.stdio import stdio_client  # noqa: E402


async def main() -> None:
    params = StdioServerParameters(command=mcp_binary(), args=[])
    async with stdio_client(params) as (read, write):
        async with ClientSession(read, write) as session:
            init = await session.initialize()
            info = field(init, "server_info", "serverInfo")
            print(f"server: {info.name} {info.version}")

            tools = (await session.list_tools()).tools
            print(f"tools ({len(tools)}): {', '.join(sorted(t.name for t in tools))}")
            assert len(tools) == 9

            summary = await session.call_tool(
                "get_portfolio_summary", {"hedger_id": "HEDGE-PHARMA-001"}
            )
            data = structured(summary)
            print("portfolio summary:", json.dumps(data, indent=2))
            assert data["total_positions"] == 3

            check = await session.call_tool(
                "check_order_compliance",
                {
                    "hedger_id": "HEDGE-PHARMA-001",
                    "jurisdiction": "US",
                    "surface_id": "FDA-APPROVAL-XYZ-2025",
                    "taxonomy": "sports",
                    "quantity": 1000,
                    "notional_usd": 630000,
                },
            )
            decision = structured(check)
            print("blocked-taxonomy check:", json.dumps(decision["decision"]))
            assert decision["approved"] is False
    print("OK")


if __name__ == "__main__":
    asyncio.run(main())
