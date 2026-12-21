---
name: eventindex-exposure
description: Report a hedger's event-risk exposure with EventIndex. Use when the user asks about a treasury or risk portfolio's event or calendar risk, unhedged exposures, positions, P&L, CRR (calendar-risk reduction), which events could hit the budget, or which surface would hedge an exposure. Reads everything from the eventindex MCP tools and cites them.
---

# Event-risk exposure for a portfolio

Answer from the eventindex MCP tools only. Every number you give must come from a tool result in this conversation; name the tool next to it. Do not estimate, extrapolate or fill gaps from general knowledge.

## Before you start

- You need the eventindex MCP tools (`list_hedgers`, `get_portfolio`, `get_portfolio_summary`, `get_unhedged_exposures`, `list_surfaces`, `get_market_snapshot`). If they are missing, run `eventindex-mcp --version`. If that fails, tell the user to install it with `cargo install --locked --git https://github.com/esploro-group/eventindex eventindex-mcp` and stop.
- **Demo data.** Today the portfolio and market tools serve the bundled demo dataset (`HEDGE-PHARMA-001` and a handful of surfaces), not the user's own book. Serving real portfolios from storage is open issue [#16](https://github.com/esploro-group/eventindex/issues/16). Say "demo dataset" in every report. If the user names a hedger that `list_hedgers` does not return, say so; do not invent one.

## Workflow

1. **Find the hedger.** Call `list_hedgers`. Use the id the user gave, or ask which one if there are several and the request is ambiguous.
2. **Headline.** Call `get_portfolio_summary` for position count, total notional, total P&L, CRR and probability-weighted unhedged exposure.
3. **Exposures.** Call `get_unhedged_exposures`. For each exposure keep its impact, probability, risk date, priority and any recommended surface. Expected loss is impact times probability; if you compute it, show the inputs.
4. **Positions and controls.** Call `get_portfolio` when the user asks about existing hedges, hedge effectiveness, P&L by surface or routing controls.
5. **Surfaces.** For each recommended surface, call `get_market_snapshot` (bid/ask, last, implied probability) and `list_surfaces` for its category, status and expected resolution. Note when the market's implied probability differs from the exposure's own probability; do not say which is right.
6. **Report** with the template below. Order exposures by priority, then by expected loss.

## Report template

```text
Hedger:        <id> (demo dataset, eventindex-mcp <version if known>)
Summary:       <positions> positions, notional <x>, P&L <y>, CRR <z>   [get_portfolio_summary]
Unhedged:      probability-weighted <w>                                [get_portfolio_summary]
Exposures:                                                             [get_unhedged_exposures]
  <id> <description>: impact <i>, probability <p>, risk date <d>, priority <P>,
       suggested surface <s> (implied probability <q> [get_market_snapshot])
Next step:     <e.g. pre-check a hedge on <s> (eventindex-hedge-compliance skill),
               or simulate it (eventindex-hedge-simulation skill)>
```

If `crr` or a position's `hedge_ratio` is `null`, report it as "not available" (no exposure, or no exposure linked to that surface); never fill in a number. A negative value means the position adds to the loss it is linked to.

Never present this as investment or trading advice, and never imply an order was placed: every eventindex tool is read-only.

## More

- Tool reference: https://github.com/esploro-group/eventindex/blob/main/documentation/docs/integrations/mcp.md
- Product and concepts (surfaces, CRR, hedger tiers): https://github.com/esploro-group/eventindex/blob/main/docs/product.md
