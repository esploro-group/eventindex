---
name: eventindex-hedge-compliance
description: Pre-check a proposed hedge order against the EventIndex compliance policy before anyone acts on it. Use when the user asks whether an order, trade or hedge on an event-risk surface would pass compliance, is allowed in a jurisdiction, needs an MNPI attestation or EQC approval, breaches a position or notional limit, or what the compliance policy blocks. Calls check_order_compliance and quotes its decision.
---

# Check a hedge order against compliance policy

`check_order_compliance` runs the compliance router's pre-trade check on an order without placing it. The tool's decision is the answer. Do not reason your way to a different verdict, and do not call an order compliant without a tool call that says so.

## Before you start

- You need the eventindex MCP tools (`get_compliance_policy`, `check_order_compliance`, `list_surfaces`, `get_portfolio`). If they are missing, run `eventindex-mcp --version`; if that fails, tell the user to install it with `cargo install --locked --git https://github.com/esploro-group/eventindex eventindex-mcp` and stop.
- The policy is the default policy, plus `[modules.compliance_router].blocked_taxonomies` when the server was started with `--config` or `EVENTINDEX_CONFIG`. It does **not** read `blocked_jurisdictions` from that file yet (open issue [#3](https://github.com/esploro-group/eventindex/issues/3)), and `EU` covers only 13 of the 27 member states in the same issue. If the user relies on a jurisdiction block from their config, or on an EU country outside that list, tell them the check may approve an order their config means to block.
- Hedger and surface records come from the demo dataset ([#16](https://github.com/esploro-group/eventindex/issues/16)). The check itself is the production code path and runs on whatever inputs you pass.

## Workflow

1. **Collect the order.** You need: `hedger_id`, `jurisdiction` (ISO 3166-1 alpha-2: `GB`, not `UK`), `surface_id`, `side` (`buy` or `sell`), `quantity`, `notional_usd`, `tier` (`tier1` bona fide hedger, `tier2` liquidity provider, `tier3` read-only), `is_retail`, `roles`, `eqc_approved` and `has_mnpi_attestation`. Ask the user for anything you cannot look up. Do not guess a jurisdiction, tier or retail status.
2. **Look up what the tools know.**
   - `taxonomy`: the surface's `category` from `list_surfaces`. Never pick a taxonomy yourself; the check trusts what you pass.
   - `existing_position`: the hedger's current signed position on that surface from `get_portfolio` (0 if none). The limit check depends on it and on `side`.
   - Call `get_compliance_policy` if the user asks what is blocked or what the limits are.
3. **Check.** Call `check_order_compliance` with those values.
4. **Read the result.** Report `approved` and `decision`, every entry in `violations` and `warnings`, and any required attestations. If `jurisdiction_rule_found` is false, quote the `note`: the policy has no rule for that code, so the order is blocked (`UnknownJurisdiction`). Check the code with the user (ISO alpha-2: `GB`, not `UK`) rather than reporting a rejection on a typo.
5. **What would change it.** If the order is rejected, you may re-run the check with one changed input the user controls (a smaller quantity, an MNPI attestation) and report both results. Label the second as a what-if.

## Report template

```text
Order:       <side> <quantity> on <surface_id> (<taxonomy> from list_surfaces), notional <n> USD
Hedger:      <hedger_id>, <tier>, <jurisdiction>, retail <yes/no>, existing position <p> [get_portfolio]
Decision:    <approved / rejected>: <decision>                       [check_order_compliance]
Violations:  <list, or none>
Warnings:    <list, or none>
Required:    <attestations or approvals, or none>
Caveats:     <jurisdiction rule missing; #3 if a config jurisdiction block or an EU member is involved;
              demo data (#16)>
```

This is a pre-check, not an approval to trade. No eventindex tool places, routes or cancels an order; never say an order was submitted.

## More

- Policy controls (EQC, tiers, MNPI, limits): https://github.com/esploro-group/eventindex/blob/main/docs/compliance.md
- Tool reference: https://github.com/esploro-group/eventindex/blob/main/documentation/docs/integrations/mcp.md
