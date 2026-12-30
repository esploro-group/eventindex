"""Starts a real `eventindex-api` process for integration tests.

Build it first: `cargo build -p api-gateway --bin eventindex-api`
(or point EVENTINDEX_API_BIN at a binary, or EVENTINDEX_API_URL at a running server;
set EVENTINDEX_API_TOKEN if that server requires a key).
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


def _start(binary: Path, extra_args: list[str], env: dict[str, str]):
    """Start `eventindex-api` on a free loopback port; return (process, url)."""
    port = _free_port()
    proc = subprocess.Popen(
        [str(binary), "--host", "127.0.0.1", "--port", str(port), *extra_args],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        env=env,
    )
    url = f"http://127.0.0.1:{port}"
    deadline = time.time() + 20
    while time.time() < deadline:
        if proc.poll() is not None:
            pytest.fail(f"eventindex-api exited with {proc.returncode}")
        try:
            urllib.request.urlopen(url + "/health", timeout=1)
            return proc, url
        except OSError:
            time.sleep(0.1)
    proc.kill()
    pytest.fail("eventindex-api did not become healthy")


def _stop(proc) -> None:
    proc.terminate()
    proc.wait(timeout=10)


@pytest.fixture(scope="session")
def base_url():
    url = os.environ.get("EVENTINDEX_API_URL")
    if url:
        yield url
        return
    binary = _find_binary()
    if binary is None:
        pytest.skip("eventindex-api binary not built; run `cargo build -p api-gateway --bin eventindex-api`")
    # Pass EVENTINDEX_API_TOKEN through: the server then requires it, and the
    # client sends it.
    proc, url = _start(binary, [], dict(os.environ))
    yield url
    _stop(proc)


# Keys for the authenticated server; at least 32 characters each.
TREASURY_TOKEN = "treasury-" + "t" * 32
OBSERVER_TOKEN = "observer-" + "o" * 32
OTHER_HEDGER_TOKEN = "other-hedger-" + "x" * 32


@pytest.fixture(scope="session")
def secured_url(tmp_path_factory):
    """A server started with `--auth static-token` and a token file."""
    binary = _find_binary()
    if binary is None:
        pytest.skip("eventindex-api binary not built; run `cargo build -p api-gateway --bin eventindex-api`")
    tokens = tmp_path_factory.mktemp("auth") / "tokens.toml"
    tokens.write_text(
        f"""
[[token]]
user_id = "treasury@example.com"
role = "treasury"
hedger_id = "HEDGE-PHARMA-001"
token = "{TREASURY_TOKEN}"

[[token]]
user_id = "observer@example.com"
role = "observer"
hedger_id = "HEDGE-PHARMA-001"
token = "{OBSERVER_TOKEN}"

[[token]]
user_id = "cfo@other.example.com"
role = "cfo"
hedger_id = "HEDGE-OTHER"
token = "{OTHER_HEDGER_TOKEN}"
"""
    )
    env = {k: v for k, v in os.environ.items() if not k.startswith("EVENTINDEX_API_")}
    proc, url = _start(binary, ["--auth", "static-token", "--token-file", str(tokens)], env)
    yield url
    _stop(proc)


@pytest.fixture()
def client(base_url) -> EventIndexClient:
    return EventIndexClient(base_url)
