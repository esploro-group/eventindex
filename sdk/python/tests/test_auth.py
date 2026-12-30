"""Bearer-token authentication against `eventindex-api --auth static-token`."""

from __future__ import annotations

import pytest

from eventindex_client import EventIndexClient, EventIndexError

from conftest import OBSERVER_TOKEN, OTHER_HEDGER_TOKEN, TREASURY_TOKEN

HEDGER = "HEDGE-PHARMA-001"


def test_health_needs_no_token(secured_url):
    assert EventIndexClient(secured_url, token="").health()["status"] == "healthy"


@pytest.mark.parametrize("token", ["", "wrong-token", TREASURY_TOKEN[:-1]])
def test_missing_or_wrong_token_is_401(secured_url, token, monkeypatch):
    monkeypatch.delenv("EVENTINDEX_API_TOKEN", raising=False)
    client = EventIndexClient(secured_url, token=token)
    for call in (
        lambda: client.list_hedgers(),
        lambda: client.get_portfolio_summary(HEDGER),
        lambda: client.analytics_stats(),
        lambda: client.submit_order(HEDGER, "CPI-PRINT-Q1", "Buy", 1),
    ):
        with pytest.raises(EventIndexError) as e:
            call()
        assert e.value.status == 401
        assert e.value.body["code"] == "UNAUTHORIZED"


def test_observer_can_read_but_not_trade(secured_url):
    client = EventIndexClient(secured_url, token=OBSERVER_TOKEN)
    assert client.get_portfolio_summary(HEDGER).hedger_id == HEDGER
    with pytest.raises(EventIndexError) as e:
        client.submit_order(HEDGER, "CPI-PRINT-Q1", "Buy", 1)
    assert e.value.status == 403
    with pytest.raises(EventIndexError) as e:
        client.cancel_order(HEDGER, "00000000-0000-4000-8000-000000000000")
    assert e.value.status == 403


def test_token_for_another_hedger_is_403(secured_url):
    client = EventIndexClient(secured_url, token=OTHER_HEDGER_TOKEN)
    with pytest.raises(EventIndexError) as e:
        client.get_portfolio_summary(HEDGER)
    assert e.value.status == 403


def test_treasury_can_submit_and_cancel(secured_url):
    client = EventIndexClient(secured_url, token=TREASURY_TOKEN)
    ack = client.submit_order(HEDGER, "CPI-PRINT-Q1", "Buy", 10)
    assert ack.status == "Accepted"
    assert client.cancel_order(HEDGER, ack.order_id).status == "Cancelled"


def test_token_is_read_from_the_environment(secured_url, monkeypatch):
    monkeypatch.setenv("EVENTINDEX_API_TOKEN", TREASURY_TOKEN)
    assert HEDGER in EventIndexClient(secured_url).list_hedgers()
