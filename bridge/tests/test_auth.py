import pytest
from django.test import Client

from tests.conftest import issue_token

pytestmark = pytest.mark.django_db


def _bearer(token: str) -> dict:
    return {"HTTP_AUTHORIZATION": f"Bearer {token}"}


def test_me_requires_a_bearer_token(client: Client):
    response = client.get("/api/desktop/v1/me")
    assert response.status_code == 401


def test_unknown_bearer_token_is_rejected(client: Client):
    response = client.get("/api/desktop/v1/me", **_bearer("not-a-real-token"))
    assert response.status_code == 401


def test_expired_token_is_rejected(client: Client, user, application):
    issue_token(
        user,
        application,
        scope="desktop.core",
        expires_in=-30,
        token="example-expired-token",
    )
    response = client.get("/api/desktop/v1/me", **_bearer("example-expired-token"))
    assert response.status_code == 401


def test_inactive_user_is_rejected(client: Client, user, application):
    user.is_active = False
    user.save(update_fields=["is_active"])
    issue_token(user, application, scope="desktop.core", token="example-inactive-token")
    response = client.get("/api/desktop/v1/me", **_bearer("example-inactive-token"))
    assert response.status_code == 401


def test_session_cookie_is_not_a_credential(client: Client, user):
    client.force_login(user)
    response = client.get("/api/desktop/v1/me")
    assert response.status_code == 401


def test_session_cookie_does_not_override_the_token_user(
    client: Client, user, other_user, application
):
    issue_token(
        other_user,
        application,
        scope="desktop.core",
        token="example-other-user-token",
    )
    client.force_login(user)
    response = client.get("/api/desktop/v1/me", **_bearer("example-other-user-token"))
    assert response.status_code == 200
    assert response.json()["username"] == "other"


def test_query_string_token_is_ignored(client: Client, core_token):
    response = client.get(
        "/api/desktop/v1/me",
        {"access_token": core_token.token},
    )
    assert response.status_code == 401


def test_valid_token_returns_the_account(client: Client, core_token):
    response = client.get("/api/desktop/v1/me", **_bearer(core_token.token))
    assert response.status_code == 200
    body = response.json()
    assert body["username"] == "pilot"
    assert body["groups"] == ["Members"]
    assert body["is_staff"] is False
    assert body["is_superuser"] is False
    assert body["auth_groups"] == [{"id": core_token.user.groups.get().pk, "name": "Members"}]
    assert body["smart_groups"] == []
    assert "auth.view_group" in body["permissions"]
    assert "desktop.core" in body["scopes"]
    assert body["main_character"] is None
    assert body["characters"] == []
    assert body["state"] is None
    # Which modules are available is covered in test_modules.py.
    assert isinstance(body["modules_available"], list)
    assert "email" not in body
    assert core_token.token not in response.content.decode()
    assert response["Cache-Control"] == "no-store"
    assert "Access-Control-Allow-Origin" not in response


def test_token_value_is_not_echoed_on_failure(client: Client):
    secret = "example-access-token-does-not-exist"
    response = client.get("/api/desktop/v1/me", **_bearer(secret))
    assert response.status_code == 401
    assert secret not in response.content.decode()
