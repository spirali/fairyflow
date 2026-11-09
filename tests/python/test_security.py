"""Only the launched window can reach project data (FR-013)."""

import json
import urllib.request

import pytest
from websockets.exceptions import InvalidStatus
from websockets.sync.client import connect


def ws_url(editor, secret):
    return f"ws://127.0.0.1:{editor.port}/ws?secret={secret}"


def origin(editor):
    return f"http://127.0.0.1:{editor.port}"


def test_correct_secret_and_origin_receive_state(editor):
    with connect(ws_url(editor, editor.secret), origin=origin(editor)) as socket:
        message = json.loads(socket.recv(timeout=5))
    assert message["type"] == "state"
    assert message["scenes"][0]["name"] == "scene-1"


def refused_status(url, **options):
    with pytest.raises(InvalidStatus) as refused:
        with connect(url, **options):
            pass
    return refused.value.response.status_code


def test_missing_secret_is_refused(editor):
    url = f"ws://127.0.0.1:{editor.port}/ws"
    assert refused_status(url, origin=origin(editor)) == 401


def test_wrong_secret_is_refused(editor):
    wrong = "0" * len(editor.secret)
    assert refused_status(ws_url(editor, wrong), origin=origin(editor)) == 401


def test_foreign_origin_is_refused(editor):
    url = ws_url(editor, editor.secret)
    assert refused_status(url, origin="http://evil.example") == 403


def test_missing_origin_is_refused(editor):
    assert refused_status(ws_url(editor, editor.secret)) == 403


def test_server_listens_only_on_loopback(editor):
    with open("/proc/net/tcp") as table:
        rows = [line.split() for line in table.readlines()[1:]]
    matching = [r for r in rows if int(r[1].split(":")[1], 16) == editor.port and r[3] == "0A"]
    assert matching, "listening socket not found"
    assert all(r[1].startswith("0100007F:") for r in matching)


def test_static_page_contains_no_project_data(editor):
    with urllib.request.urlopen(f"http://127.0.0.1:{editor.port}/") as response:
        page = response.read().decode()
    assert "scene-1" not in page
    assert editor.secret not in page
