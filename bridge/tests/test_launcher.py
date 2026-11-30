import json

import pytest
from django.test import Client, RequestFactory

from aa_desktop_bridge.launcher import visible_links
from tests.conftest import issue_token

pytestmark = pytest.mark.django_db


class _Item:
    def __init__(self, text, url_name, *, order=1000, allow=True, boom=False, html="<li>app</li>"):
        self.text = text
        self.url_name = url_name
        self.order = order
        self.count = None
        self.allow = allow
        self.boom = boom
        self.html = html

    def render(self, request):
        if self.boom:
            raise RuntimeError("hook failed")
        if not self.allow:
            return ""
        if not request.user.has_perm("auth.view_group"):
            return ""
        self.count = 2
        return self.html


def test_hidden_and_broken_hooks_are_omitted(user):
    request = RequestFactory().get("/api/desktop/v1/modules")
    request.user = user
    hooks = [
        _Item("Timers", "timers:list", order=20),
        _Item("Secret", "secret:home", order=10, allow=False),
        _Item("Broken", "timers:list", order=5, boom=True),
        _Item("Missing", "does-not-exist", order=1),
        _Item("<b>Injected</b>", "secret:home", order=30),
    ]
    # The injected item is allowed by permission, but its label is rejected
    # and replaced. The path still has to be a reversed route.
    hooks[-1].allow = True
    links = visible_links(request, hooks)
    ids = [link.id for link in links]
    assert "does-not-exist" not in ids
    assert ids[0] == "timers:list"
    assert all(link.path.startswith("/") and not link.path.startswith("//") for link in links)
    assert all("<" not in link.label for link in links)
    timers = next(link for link in links if link.id == "timers:list")
    assert timers.count == 2
    assert timers.kind == "link"


def test_a_hook_only_renders_for_the_request_user(user, other_user):
    class StaffOnly:
        text = "Staff tools"
        url_name = "timers:list"
        order = 1
        count = None

        def render(self, request):
            if not request.user.is_superuser:
                return ""
            return "visible"

    request = RequestFactory().get("/")
    request.user = other_user
    assert visible_links(request, [StaffOnly()]) == []
    user.is_superuser = True
    user.save()
    request.user = user
    links = visible_links(request, [StaffOnly()])
    assert [link.label for link in links] == ["Staff tools"]


def test_user_without_permission_sees_no_hook(other_user):
    request = RequestFactory().get("/")
    request.user = other_user
    links = visible_links(request, [_Item("Timers", "timers:list")])
    assert links == []


def test_modules_endpoint_uses_the_registry_and_hides_html(client: Client, user, application):
    token = issue_token(user, application, scope="desktop.core", token="example-modules-token")
    response = client.get(
        "/api/desktop/v1/modules",
        HTTP_AUTHORIZATION=f"Bearer {token.token}",
    )
    assert response.status_code == 200
    body = response.json()
    assert body["links"] == []
    assert body["packages"] == []
    raw = response.content.decode()
    assert "<li" not in raw
    assert token.token not in raw


def test_rendered_html_never_reaches_the_client(user):
    request = RequestFactory().get("/")
    request.user = user
    item = _Item("Timers", "timers:list", html="<script>alert(1)</script>")
    links = visible_links(request, [item])
    payload = json.dumps([link.__dict__ for link in links])
    assert "<script>" not in payload
    assert "alert" not in payload
