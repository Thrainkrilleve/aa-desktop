import pytest
from django.test import Client

from tests.conftest import issue_token

pytestmark = pytest.mark.django_db

ROUTES = ("/api/desktop/v1/me", "/api/desktop/v1/modules")


def _bearer(token: str) -> dict:
    return {"HTTP_AUTHORIZATION": f"Bearer {token}"}


@pytest.mark.parametrize("path", ROUTES)
def test_wrong_scope_is_forbidden(client: Client, user, application, path):
    issue_token(
        user,
        application,
        scope="openid profile",
        token="example-token-without-desktop-core",
    )
    response = client.get(path, **_bearer("example-token-without-desktop-core"))
    assert response.status_code == 403
    assert response.json()["detail"] == "insufficient_scope"


@pytest.mark.parametrize("path", ROUTES)
def test_desktop_core_scope_is_accepted(client: Client, user, application, path):
    issue_token(user, application, scope="desktop.core", token=f"example-ok-{path[-2:]}")
    response = client.get(path, **_bearer(f"example-ok-{path[-2:]}"))
    assert response.status_code == 200


def test_a_broader_scope_does_not_satisfy_desktop_core(client: Client, user, application):
    """Scopes are exact. A different desktop scope is not a superset."""

    issue_token(
        user,
        application,
        scope="desktop.notifications",
        token="example-notifications-only",
    )
    response = client.get("/api/desktop/v1/me", **_bearer("example-notifications-only"))
    assert response.status_code == 403


def test_discovery_stays_public_when_a_token_is_missing(client: Client):
    response = client.get("/api/desktop/v1/discovery")
    assert response.status_code == 200
