"""Starts a real `eventindex-api` process for integration tests.

Build it first: `cargo build -p api-gateway --bin eventindex-api`
(or point EVENTINDEX_API_BIN at a binary, or EVENTINDEX_API_URL at a running server).
"""

from __future__ import annotations

import os
import socket
import subprocess
import time
import urllib.request
from pathlib import Path

import pytest

from eventindex_client import EventIndexClient

REPO_ROOT = Path(__file__).resolve().parents[3]


def _free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def _find_binary() -> Path | None:
    env = os.environ.get("EVENTINDEX_API_BIN")
    if env:
        return Path(env)
    target = Path(os.environ.get("CARGO_TARGET_DIR", REPO_ROOT / "target"))
    for profile in ("debug", "release"):
        candidate = target / profile / "eventindex-api"
        if candidate.exists():
            return candidate
    return None


@pytest.fixture(scope="session")
def base_url():
    url = os.environ.get("EVENTINDEX_API_URL")
    if url:
        yield url
        return
    binary = _find_binary()
    if binary is None:
        pytest.skip("eventindex-api binary not built; run `cargo build -p api-gateway --bin eventindex-api`")
    port = _free_port()
    proc = subprocess.Popen(
        [str(binary), "--host", "127.0.0.1", "--port", str(port)],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    url = f"http://127.0.0.1:{port}"
    deadline = time.time() + 20
    while time.time() < deadline:
        try:
            urllib.request.urlopen(url + "/health", timeout=1)
            break
        except OSError:
            time.sleep(0.1)
    else:
        proc.kill()
        pytest.fail("eventindex-api did not become healthy")
    yield url
    proc.terminate()
    proc.wait(timeout=10)


@pytest.fixture()
def client(base_url) -> EventIndexClient:
    return EventIndexClient(base_url)
