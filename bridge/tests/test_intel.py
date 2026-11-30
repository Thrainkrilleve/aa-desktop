"""Jump-bridge sync. ESI itself is stubbed; the route stays bearer-only."""

import pytest
from django.test import Client

from aa_desktop_bridge import intel
from aa_desktop_bridge.intel import (
    REQUIRED_SCOPES,
    SCOPE_MESSAGE,
    bridges_from_structures,
    collect_bridges,
    split_gate_name,
)
from tests.conftest import issue_token

pytestmark = pytest.mark.django_db


def test_only_an_ansiblex_name_becomes_a_directed_bridge():
    assert split_gate_name("Jita » Perimeter") == ("Jita", "Perimeter")
    assert split_gate_name("Jita » Jita") is None
    rows = bridges_from_structures(
        [
            {"name": "Jita » Perimeter", "type_id": 35841},
            {"name": "Jita » Perimeter", "type_id": 35841},
            {"name": "Amarr » Jita", "type_id": 99999},
            {"name": "A keepstar", "type_id": 35841},
        ]
    )
    assert rows == [
        {"from_name": "Jita", "to_name": "Perimeter", "source": "esi"}
    ]


def test_missing_scopes_name_the_two_esi_scopes():
    report = collect_bridges(object(), loader=lambda _user: ("missing_scopes",))
    assert report["bridges"] == []
    assert report["error"] == SCOPE_MESSAGE
    assert report["scopes_needed"] == list(REQUIRED_SCOPES)
    assert "example.com" not in report["error"]


def test_the_route_is_bearer_only_and_returns_the_stubbed_gates(client: Client, user, application, monkeypatch):
    def loader(_user):
        return (
            "ok",
            [{"name": "Jita » Perimeter", "type_id": 35841}],
        )

    monkeypatch.setattr(intel, "load_from_django_esi", loader)
    secret = "example-bridge-sync-token"
    issue_token(user, application, scope="desktop.core", token=secret)

    anonymous = client.get("/api/desktop/v1/intel/bridges")
    assert anonymous.status_code == 401
    assert secret not in anonymous.content.decode()

    response = client.get(
        "/api/desktop/v1/intel/bridges",
        HTTP_AUTHORIZATION=f"Bearer {secret}",
    )
    assert response.status_code == 200
    body = response.json()
    assert body["bridges"] == [
        {"from_name": "Jita", "to_name": "Perimeter", "source": "esi"}
    ]
    assert body["error"] is None
    assert body["scopes_needed"] == []
    assert secret not in response.content.decode()
    assert response["Cache-Control"] == "no-store"
