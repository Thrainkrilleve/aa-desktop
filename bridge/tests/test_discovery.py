import pytest
from django.test import Client, override_settings

pytestmark = pytest.mark.django_db


def test_discovery_is_public_and_does_not_echo_the_host(client: Client):
    response = client.get("/api/desktop/v1/discovery", HTTP_HOST="testserver")
    assert response.status_code == 200
    body = response.json()
    raw = response.content.decode()
    assert "testserver" not in raw
    assert "http://" not in raw
    assert "https://" not in raw
    assert body["api"] == "aa-desktop-bridge"
    assert body["api_version"] == 1
    assert body["client_id"] == "example-desktop-public-client"
    assert body["issuer_path"] == "/o"
    assert body["authorization_endpoint_path"].startswith("/")
    assert body["token_endpoint_path"].startswith("/")
    assert body["jwks_uri_path"].startswith("/")
    assert body["signature"] is None
    assert body["signature_scheme"] == "ed25519"
    assert body["signature_enforced"] is False
    assert body["services"] == {}
    assert body["site_name"] is None
    names = {scope["name"] for scope in body["scopes"]}
    assert "desktop.core" in names
    assert response["Cache-Control"] == "no-store"
    assert "Access-Control-Allow-Origin" not in response


@override_settings(AA_DESKTOP_OIDC_CLIENT_ID="")
def test_missing_client_id_is_null_not_a_placeholder(client: Client):
    response = client.get("/api/desktop/v1/discovery")
    assert response.status_code == 200
    assert response.json()["client_id"] is None


@override_settings(SITE_NAME="Example Auth")
def test_site_name_comes_from_settings_not_the_host(client: Client):
    response = client.get("/api/desktop/v1/discovery", HTTP_HOST="testserver")
    assert response.status_code == 200
    assert response.json()["site_name"] == "Example Auth"
    assert "testserver" not in response.content.decode()


def test_docs_are_not_published(client: Client):
    for path in ("/api/desktop/v1/docs", "/api/desktop/v1/openapi.json"):
        response = client.get(path)
        assert response.status_code == 404
