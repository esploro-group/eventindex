"""Use EventIndex MCP tools from the OpenAI Agents SDK.

Without an API key this connects, lists tools and calls one directly:

    uv run --with openai-agents examples/mcp/openai_agents.py

With OPENAI_API_KEY set it also runs an agent over the tools:

    OPENAI_API_KEY=... uv run --with openai-agents examples/mcp/openai_agents.py --agent
"""

from __future__ import annotations

import asyncio
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

from _binary import mcp_binary, structured  # noqa: E402
from agents import Agent, Runner  # noqa: E402
from agents.mcp import MCPServerStdio  # noqa: E402

INSTRUCTIONS = (
    "You are a treasury risk analyst. Use the EventIndex tools to quantify event-driven "
    "budget risk. Always run check_order_compliance before suggesting a hedge, and state "
    "clearly that tool output is decision support, not an approval."
)


async def main(run_agent: bool) -> None:
    async with MCPServerStdio(
        name="eventindex", params={"command": mcp_binary(), "args": []}
    ) as server:
        tools = await server.list_tools()
        print("MCP tools:", sorted(t.name for t in tools))

        result = await server.call_tool(
            "simulate_hedge_scenario",
            {
                "base_revenue": 120_000_000,
                "base_costs": 95_000_000,
                "risk_events": [
                    {
                        "name": "FDA approval slips one quarter",
                        "probability": 0.35,
                        "impact_min": 2_000_000,
                        "impact_mode": 5_000_000,
                        "impact_max": 9_000_000,
                        "hedge_effectiveness": 0.8,
                        "hedge_cost": 400_000,
                    }
                ],
                "num_simulations": 5000,
                "seed": 7,
            },
        )
        data = structured(result)
        print(
            "VaR95 unhedged / hedged:",
            round(data["base_case"]["var_95"]),
            "/",
            round(data["hedged_case"]["var_95"]),
        )

        if run_agent:
            agent = Agent(name="EventIndex analyst", instructions=INSTRUCTIONS, mcp_servers=[server])
            out = await Runner.run(
                agent,
                "What are HEDGE-PHARMA-001's unhedged exposures, and what is the "
                "probability-weighted total?",
            )
            print(out.final_output)


if __name__ == "__main__":
    asyncio.run(main("--agent" in sys.argv))
