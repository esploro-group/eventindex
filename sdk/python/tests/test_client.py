import pytest

from eventindex_client import EventIndexClient, EventIndexError

HEDGER = "HEDGE-PHARMA-001"


def test_health(client):
    assert client.health()["status"] == "healthy"


def test_surfaces_and_market(client):
    surfaces = client.list_surfaces()
    ids = {s.surface_id for s in surfaces}
    assert "FDA-APPROVAL-XYZ" in ids
    snap = client.get_market("FDA-APPROVAL-XYZ")
    assert snap.best_bid == 0.62 and snap.best_ask == 0.65
    assert snap.spread == pytest.approx(0.03)


def test_portfolio(client):
    assert client.list_hedgers() == [HEDGER]
    summary = client.get_portfolio_summary(HEDGER)
    assert summary.total_positions == 3
    assert summary.unhedged_count == 2
    assert summary.unhedged_value == pytest.approx(3_500_000.0)
    # Only FED-RATE-MAR (short 5,000) hedges an exposure (EXP-002, p=0.6).
    assert summary.crr == pytest.approx(-3_000.0 / 3_500_000.0 * 100.0)
    positions = client.get_positions(HEDGER)
    ratios = {p.surface_id: p.hedge_ratio for p in positions}
    assert ratios["FED-RATE-MAR"] == pytest.approx(-5_000.0 / 2_500_000.0)
    assert ratios["FDA-APPROVAL-XYZ"] is None
    assert ratios["CPI-PRINT-Q1"] is None
    assert {p.surface_id for p in positions} == {
        "FDA-APPROVAL-XYZ",
        "FED-RATE-MAR",
        "CPI-PRINT-Q1",
    }
    exposures = client.get_exposures(HEDGER)
    assert sum(e.expected_impact for e in exposures) == pytest.approx(summary.unhedged_value)
    assert "crr_metrics" in client.get_portfolio(HEDGER)
    crr = client.get_crr(HEDGER)
    assert crr["hedged_vs_unhedged"]["hedged_exposure"] == pytest.approx(3_503_000.0)
    assert crr["crr_trend"] == []
    assert all(m["win_rate"] is None for m in crr["surface_performance"])
    assert client.get_routing_controls(HEDGER)["venue_routing_enabled"] is True


def test_order_ack_and_cancel(client):
    ack = client.submit_order(HEDGER, "CPI-PRINT-Q1", "Buy", 100, price=0.57)
    assert ack.status == "Accepted"
    assert ack.raw["compliance"]["approved"] is True
    cancelled = client.cancel_order(HEDGER, ack.order_id)
    assert cancelled.status == "Cancelled"


def test_order_rejected_by_compliance(client):
    # The demo hedger already holds the US position limit on FDA-APPROVAL-XYZ.
    with pytest.raises(EventIndexError) as e:
        client.submit_order(HEDGER, "FDA-APPROVAL-XYZ", "Buy", 100, price=0.64)
    assert e.value.status == 422
    violations = e.value.body["compliance"]["violations"]
    assert violations[0]["violation_type"] == "PositionLimitExceeded"


def test_order_unknown_hedger_surface_and_order(client):
    with pytest.raises(EventIndexError) as e:
        client.submit_order("NOPE", "CPI-PRINT-Q1", "Buy", 1)
    assert e.value.status == 404
    with pytest.raises(EventIndexError) as e:
        client.submit_order(HEDGER, "NOPE", "Buy", 1)
    assert e.value.status == 404
    with pytest.raises(EventIndexError) as e:
        client.cancel_order(HEDGER, "00000000-0000-4000-8000-000000000000")
    assert e.value.status == 404


def test_not_found_raises(client):
    with pytest.raises(EventIndexError) as e:
        client.get_portfolio_summary("NOPE")
    assert e.value.status == 404


def test_unreachable_server():
    with pytest.raises(EventIndexError):
        EventIndexClient("http://127.0.0.1:9", timeout=0.5).health()
