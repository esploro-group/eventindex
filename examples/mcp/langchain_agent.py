"""Use EventIndex MCP tools from LangChain / LangGraph.

Tool loading and direct tool calls need no LLM:

    uv run --with langchain-mcp-adapters examples/mcp/langchain_agent.py

To run a ReAct agent over the tools, also install a chat model integration
and set its API key, e.g.:

    OPENAI_API_KEY=... uv run --with langchain-mcp-adapters --with langgraph \
        --with langchain-openai examples/mcp/langchain_agent.py --agent
"""

from __future__ import annotations

import asyncio
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

from _binary import mcp_binary  # noqa: E402
from langchain_mcp_adapters.client import MultiServerMCPClient  # noqa: E402

QUESTION = (
    "For hedger HEDGE-PHARMA-001, list the unhedged exposures, then check whether a "
    "US tier-1 buy of 1,000 contracts (USD 630,000 notional) on FDA-APPROVAL-XYZ-2025 "
    "(taxonomy 'regulatory') passes pre-trade compliance."
)


async def main(run_agent: bool) -> None:
    client = MultiServerMCPClient(
        {"eventindex": {"command": mcp_binary(), "args": [], "transport": "stdio"}}
    )
    tools = await client.get_tools()
    print("LangChain tools:", sorted(t.name for t in tools))

    by_name = {t.name: t for t in tools}
    result = await by_name["get_unhedged_exposures"].ainvoke({"hedger_id": "HEDGE-PHARMA-001"})
    print("get_unhedged_exposures ->", str(result)[:300], "...")

    if run_agent:
        from langchain_openai import ChatOpenAI
        from langgraph.prebuilt import create_react_agent

        agent = create_react_agent(ChatOpenAI(model="gpt-4.1-mini"), tools)
        out = await agent.ainvoke({"messages": [("user", QUESTION)]})
        print(out["messages"][-1].content)


if __name__ == "__main__":
    asyncio.run(main("--agent" in sys.argv))
