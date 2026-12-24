---
description: Check that eventindex-mcp is installed and its tools answer, without changing anything
allowed-tools: Bash(eventindex-mcp --version), Bash(eventindex-mcp --self-check), Bash(command -v eventindex-mcp)
---

Check the EventIndex setup and report each step as ok or failed, with the fix for anything that failed:

1. Run `eventindex-mcp --version`. If it fails, the fix is `cargo install --locked --git https://github.com/esploro-group/eventindex eventindex-mcp` (Rust 1.89+, a C/C++ toolchain), or set `EVENTINDEX_MCP_BIN` to the binary's full path, then restart the session. Stop here if it is missing.
2. Run `eventindex-mcp --self-check`. It runs the server's own checks outside the MCP connection (tool catalogue, `list_hedgers`, a blocked `sports` order) and prints one `ok` or `FAIL` line per check. Report any `FAIL` line. If every line is `ok` but the tools in the next step are missing, the binary works and the harness's MCP configuration is at fault.
3. Check that the eventindex MCP tools are available to you (`list_surfaces`, `check_event_window`, `get_market_snapshot`, `list_hedgers`, `get_portfolio`, `get_portfolio_summary`, `get_unhedged_exposures`, `get_compliance_policy`, `check_order_compliance`, `simulate_hedge_scenario`). If they are not, say so and suggest `/mcp` to see the server's status.
4. Call `list_hedgers` and `get_portfolio_summary` for the first hedger. Report the hedger id and position count, and say that this is the bundled demo dataset (issue #16).
5. Call `check_order_compliance` with hedger `HEDGE-PHARMA-001`, jurisdiction `US`, surface `FDA-APPROVAL-XYZ`, taxonomy `sports`, quantity 1000 and notional_usd 630000. It must be rejected because the `sports` taxonomy is blocked; quote the decision.

Every eventindex tool is read-only, so this check changes nothing.
