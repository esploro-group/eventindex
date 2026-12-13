from eventindex_client.models import MarketSnapshot, UnhedgedExposure, _dt


def test_datetime_parsing_handles_nanoseconds_and_z():
    dt = _dt("2026-12-12T10:11:12.123456789Z")
    assert dt is not None and dt.microsecond == 123456 and dt.utcoffset().total_seconds() == 0


def test_spread_and_expected_impact():
    snap = MarketSnapshot.from_json(
        {"surface_id": "S", "best_bid": 0.62, "best_ask": 0.65, "volume_24h": 1, "timestamp": None}
    )
    assert snap.spread == 0.03
    exp = UnhedgedExposure.from_json(
        {
            "exposure_id": "E",
            "description": "d",
            "category": "Macro",
            "estimated_impact": 2_500_000.0,
            "probability": 0.6,
            "priority": "Medium",
        }
    )
    assert exp.expected_impact == 1_500_000.0
