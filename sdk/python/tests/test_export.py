import pytest

duckdb = pytest.importorskip("duckdb")

from eventindex_client.export import to_duckdb, to_parquet  # noqa: E402


def test_duckdb_tables(client):
    con = to_duckdb(client)
    n_pos = con.execute("SELECT count(*) FROM positions").fetchall()[0][0]
    assert n_pos == 3
    total = con.execute(
        "SELECT sum(estimated_impact * probability) FROM exposures WHERE hedger_id = 'HEDGE-PHARMA-001'"
    ).fetchall()[0][0]
    assert total == pytest.approx(3_500_000.0)


def test_parquet_files(client, tmp_path):
    written = to_parquet(client, tmp_path)
    assert set(written) == {"surfaces", "market_snapshots", "positions", "exposures"}
    n = duckdb.sql(f"SELECT count(*) FROM '{written['surfaces']}'").fetchall()[0][0]
    assert n == 5
