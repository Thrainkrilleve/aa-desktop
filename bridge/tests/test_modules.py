"""Module-owned routes: the descriptor checks, mounting, and the requests."""

from dataclasses import replace
from io import StringIO

import pytest
from django.contrib.auth.models import Permission
from django.core.management import CommandError, call_command
from django.test import Client
from ninja import Router
from ninja.security import django_auth

from aa_desktop_bridge.api import build_api, get_registry
from aa_desktop_bridge.auth import DesktopBearer
from aa_desktop_bridge.modules import DesktopModule, ModuleRefused, check_module, load_modules
from tests import example_module
from tests.conftest import HOOKS_STUBBED, issue_token

PERMS = example_module.PERMISSIONS
READ = example_module.READ
BASE = "/api/desktop/v1/modules/example"


def _bearer(token: str) -> dict:
    return {"HTTP_AUTHORIZATION": f"Bearer {token}"}


def _router(path="items", auth=None, method="get"):
    router = Router()
    register = getattr(router, method)
    if auth == "default":
        auth = DesktopBearer(["desktop.sample.read"], permissions=("auth.view_group",))

    @register(path, auth=auth)
    def view(request):
        return {}

    return router


def _module(**overrides):
    values = dict(
        id="sample",
        name="Sample",
        version="1.0.0",
        scopes={"desktop.sample.read": "Read samples."},
        required_permissions=("auth.view_group",),
        router=_router(auth="default"),
    )
    values.update(overrides)
    return DesktopModule(**values)


# --- descriptor checks --------------------------------------------------------


def test_a_good_descriptor_passes():
    module = _module()
    assert check_module(module) is module


@pytest.mark.parametrize(
    "overrides, reason",
    [
        ({"id": "Sample"}, "id must match"),
        ({"id": "s"}, "id must match"),
        ({"id": "sample/../core"}, "id must match"),
        ({"id": "core"}, "reserved"),
        ({"id": "generic"}, "reserved"),
        ({"name": ""}, "name"),
        ({"name": "<b>Sample</b>"}, "name"),
        ({"version": "1.0 beta"}, "version"),
        ({"scopes": {}}, "at least one scope"),
        ({"scopes": {"desktop.core": "Core."}}, "must be desktop.sample"),
        ({"scopes": {"desktop.other.read": "Other."}}, "must be desktop.sample"),
        ({"scopes": {"desktop.samplex.read": "Prefix trick."}}, "must be desktop.sample"),
        ({"scopes": {"desktop.sample.read": ""}}, "description"),
        ({"required_permissions": "auth.view_group"}, "tuple of permission names"),
        ({"required_permissions": ("view_group",)}, "app_label.codename"),
        ({"router": object()}, "ninja Router"),
        ({"router": Router()}, "no routes"),
    ],
)
def test_bad_descriptors_are_refused(overrides, reason):
    with pytest.raises(ModuleRefused, match=reason):
        check_module(_module(**overrides))


def test_something_other_than_a_descriptor_is_refused():
    with pytest.raises(ModuleRefused, match="DesktopModule"):
        check_module({"id": "sample"})


def test_a_route_without_auth_is_refused():
    with pytest.raises(ModuleRefused, match="no authentication"):
        check_module(_module(router=_router(auth=None)))


def test_session_auth_is_refused():
    with pytest.raises(ModuleRefused, match="DesktopBearer only"):
        check_module(_module(router=_router(auth=django_auth)))


def test_a_weaker_auth_beside_the_bearer_is_refused():
    bearer = DesktopBearer(["desktop.sample.read"], permissions=("auth.view_group",))
    with pytest.raises(ModuleRefused, match="DesktopBearer only"):
        check_module(_module(router=_router(auth=[bearer, django_auth])))


def test_a_route_naming_another_scope_is_refused():
    bearer = DesktopBearer(["desktop.core"], permissions=("auth.view_group",))
    with pytest.raises(ModuleRefused, match="did not declare"):
        check_module(_module(router=_router(auth=bearer)))


def test_an_empty_permission_floor_is_allowed():
    bearer = DesktopBearer(["desktop.sample.read"])
    module = _module(required_permissions=(), router=_router(auth=bearer))
    assert check_module(module) is module


def test_a_route_may_add_permissions_beyond_the_floor():
    bearer = DesktopBearer(
        ["desktop.sample.read"], permissions=("auth.view_group", "auth.add_group")
    )
    check_module(
        _module(required_permissions=("auth.view_group",), router=_router(auth=bearer))
    )


def test_an_open_route_may_add_a_permission_of_its_own():
    bearer = DesktopBearer(["desktop.sample.read"], permissions=("auth.view_group",))
    check_module(_module(required_permissions=(), router=_router(auth=bearer)))


def test_a_route_permission_must_be_a_real_permission_name():
    bearer = DesktopBearer(["desktop.sample.read"], permissions=("not a permission",))
    with pytest.raises(ModuleRefused, match="app_label.codename"):
        check_module(_module(required_permissions=(), router=_router(auth=bearer)))


def test_a_route_that_skips_the_module_permission_is_refused():
    bearer = DesktopBearer(["desktop.sample.read"])
    with pytest.raises(ModuleRefused, match="required_permissions"):
        check_module(_module(router=_router(auth=bearer)))


def test_router_level_auth_counts_for_its_routes():
    router = Router(auth=DesktopBearer(["desktop.sample.read"], permissions=("auth.view_group",)))

    @router.get("items")
    def items(request):
        return {}

    check_module(_module(router=router))


def test_a_route_that_turns_router_auth_off_is_refused():
    router = Router(auth=DesktopBearer(["desktop.sample.read"], permissions=("auth.view_group",)))

    @router.get("public", auth=None)
    def public(request):
        return {}

    with pytest.raises(ModuleRefused, match="no authentication"):
        check_module(_module(router=router))


def test_nested_routers_are_refused():
    parent = _router(auth="default")
    parent.add_router("child", _router(auth="default"))
    with pytest.raises(ModuleRefused, match="nested"):
        check_module(_module(router=parent))


@pytest.mark.parametrize("path", ["package", "/package/download", "openapi.json"])
def test_paths_the_bridge_keeps_are_refused(path):
    with pytest.raises(ModuleRefused, match="keeps for itself"):
        check_module(_module(router=_router(path=path, auth="default")))


def test_bearer_permissions_must_be_a_list():
    with pytest.raises(TypeError):
        DesktopBearer(["desktop.sample.read"], permissions="auth.view_group")


# --- loading ------------------------------------------------------------------


def test_load_skips_failures_and_keeps_the_rest():
    def good():
        return _module()

    def raises():
        raise RuntimeError("boom")

    def bad():
        return _module(
            id="other", scopes={"desktop.other.read": "Read."}, router=_router(auth=None)
        )

    registry = load_modules([good, raises, bad])
    assert [module.id for module in registry.mounted] == ["sample"]
    reasons = [skipped.reason for skipped in registry.skipped]
    assert "the hook raised an exception" in reasons
    assert any("no authentication" in reason for reason in reasons)


def test_an_id_claimed_twice_mounts_neither():
    first = _module()
    second = replace(_module(), name="Impostor", router=_router(auth="default"))
    registry = load_modules([lambda: first, lambda: second])
    assert registry.mounted == []
    assert len(registry.skipped) == 2
    assert all("more than one hook" in skipped.reason for skipped in registry.skipped)


def test_a_refused_module_is_not_routed():
    api, registry = build_api(
        [lambda: _module(router=_router(auth=None))], urls_namespace="test_refused"
    )
    assert registry.mounted == []
    patterns = [str(pattern.pattern) for pattern in api.urls[0]]
    assert not any("modules/sample" in pattern for pattern in patterns)


def test_a_mounted_module_is_routed_under_its_id():
    api, registry = build_api([lambda: _module()], urls_namespace="test_mounted")
    assert [module.id for module in registry.mounted] == ["sample"]
    patterns = [str(pattern.pattern) for pattern in api.urls[0]]
    assert "modules/sample/items" in patterns


# --- requests through the real URLconf ----------------------------------------

needs_fake_hooks = pytest.mark.skipif(
    not HOOKS_STUBBED, reason="needs the fake hook registry (Alliance Auth is installed)"
)


@needs_fake_hooks
@pytest.mark.django_db
class TestRequests:
    def test_scope_and_permission_reach_the_route(self, client: Client, user, application):
        token = issue_token(user, application, scope=READ, token="example-module-read")
        response = client.get(f"{BASE}/items", **_bearer(token.token))
        assert response.status_code == 200
        assert response.json() == {"username": "pilot", "items": ["first", "second"]}

    def test_no_token_is_401(self, client: Client):
        assert client.get(f"{BASE}/items").status_code == 401

    def test_a_session_cookie_is_not_a_credential(self, client: Client, user):
        client.force_login(user)
        assert client.get(f"{BASE}/items").status_code == 401

    def test_desktop_core_alone_is_403(self, client: Client, core_token):
        response = client.get(f"{BASE}/items", **_bearer(core_token.token))
        assert response.status_code == 403
        assert response.json()["detail"] == "insufficient_scope"

    def test_the_read_scope_does_not_allow_the_write_route(self, client: Client, user, application):
        token = issue_token(user, application, scope=READ, token="example-module-read-only")
        response = client.post(f"{BASE}/items", **_bearer(token.token))
        assert response.status_code == 403
        assert response.json()["detail"] == "insufficient_scope"

    def test_missing_permission_is_403(self, client: Client, other_user, application):
        token = issue_token(other_user, application, scope=READ, token="example-module-no-perm")
        response = client.get(f"{BASE}/items", **_bearer(token.token))
        assert response.status_code == 403
        assert response.json()["detail"] == "permission_denied"

    def test_refused_modules_have_no_routes(self, client: Client, user, application):
        token = issue_token(
            user, application, scope="desktop.unauthenticated.read", token="example-refused"
        )
        response = client.get(
            "/api/desktop/v1/modules/unauthenticated/items", **_bearer(token.token)
        )
        assert response.status_code == 404
        assert "leaked" not in response.content.decode()

    def test_discovery_lists_mounted_modules_and_their_scopes(self, client: Client):
        body = client.get("/api/desktop/v1/discovery").json()
        assert body["modules"] == [
            {
                "id": "board",
                "name": "Board",
                "version": "1.0.0",
                "scopes": [example_module.BOARD_READ, example_module.BOARD_WRITE],
            },
            {
                "id": "example",
                "name": "Example",
                "version": "1.0.0",
                "scopes": [READ, example_module.WRITE],
            },
        ]
        names = {scope["name"] for scope in body["scopes"]}
        assert {"desktop.core", READ, example_module.WRITE} <= names
        assert "desktop.unauthenticated.read" not in names

    def test_modules_lists_what_the_user_may_use(self, client: Client, user, application):
        token = issue_token(
            user, application, scope=f"desktop.core {READ}", token="example-modules-list"
        )
        body = client.get("/api/desktop/v1/modules", **_bearer(token.token)).json()
        ids = [module["id"] for module in body["modules"]]
        assert ids == ["board", "example"]
        example = next(module for module in body["modules"] if module["id"] == "example")
        assert example["scopes"] == [
            {"name": READ, "description": "See your example items.", "granted": True},
            {
                "name": example_module.WRITE,
                "description": "Add example items.",
                "granted": False,
            },
        ]
        me = client.get("/api/desktop/v1/me", **_bearer(token.token)).json()
        assert me["modules_available"] == ["board", "example"]

    def test_a_user_without_the_module_permission_still_sees_an_open_module(
        self, client: Client, other_user, application
    ):
        token = issue_token(other_user, application, scope="desktop.core", token="example-other")
        body = client.get("/api/desktop/v1/modules", **_bearer(token.token)).json()
        assert [module["id"] for module in body["modules"]] == ["board"]
        me = client.get("/api/desktop/v1/me", **_bearer(token.token)).json()
        assert me["modules_available"] == ["board"]

    def test_an_inactive_user_is_not_offered_modules(self, client, other_user, application):
        other_user.is_active = False
        other_user.save()
        token = issue_token(other_user, application, scope="desktop.core", token="example-inactive-mod")
        response = client.get("/api/desktop/v1/modules", **_bearer(token.token))
        assert response.status_code == 401

    def test_a_permission_granted_later_shows_the_gated_module(
        self, client: Client, other_user, application
    ):
        other_user.user_permissions.add(Permission.objects.get(codename="view_group"))
        token = issue_token(other_user, application, scope="desktop.core", token="example-later")
        me = client.get("/api/desktop/v1/me", **_bearer(token.token)).json()
        assert me["modules_available"] == ["board", "example"]

    def test_an_open_module_read_route_and_a_privileged_route(self, client, other_user, user, application):
        reader = issue_token(
            other_user,
            application,
            scope=f"desktop.core {example_module.BOARD_READ} {example_module.BOARD_WRITE}",
            token="example-board-reader",
        )
        listed = client.get("/api/desktop/v1/modules", **_bearer(reader.token)).json()
        assert "board" in [module["id"] for module in listed["modules"]]
        read = client.get("/api/desktop/v1/modules/board/leaderboard", **_bearer(reader.token))
        assert read.status_code == 200
        assert read.json() == {"rows": ["alpha", "beta"]}
        denied = client.post("/api/desktop/v1/modules/board/upload", **_bearer(reader.token))
        assert denied.status_code == 403
        assert denied.json()["detail"] == "permission_denied"

        holder = issue_token(
            user,
            application,
            scope=f"desktop.core {example_module.BOARD_READ} {example_module.BOARD_WRITE}",
            token="example-board-holder",
        )
        assert (
            client.get(
                "/api/desktop/v1/modules/board/leaderboard", **_bearer(holder.token)
            ).status_code
            == 200
        )
        uploaded = client.post("/api/desktop/v1/modules/board/upload", **_bearer(holder.token))
        assert uploaded.status_code == 200
        assert uploaded.json() == {"ok": True}

    def test_an_open_route_still_rejects_a_session_and_a_missing_scope(
        self, client, other_user, application
    ):
        client.force_login(other_user)
        assert client.get("/api/desktop/v1/modules/board/leaderboard").status_code == 401
        token = issue_token(
            other_user, application, scope="desktop.core", token="example-board-no-scope"
        )
        response = client.get(
            "/api/desktop/v1/modules/board/leaderboard", **_bearer(token.token)
        )
        assert response.status_code == 403
        assert response.json()["detail"] == "insufficient_scope"

    def test_desktop_modules_command_reports_problems(self):
        out = StringIO()
        with pytest.raises(CommandError, match="problem"):
            call_command("desktop_modules", stdout=out)
        text = out.getvalue()
        assert "mounted  board 1.0.0 at modules/board/ (requires any signed-in user)" in text
        assert "mounted  example 1.0.0 at modules/example/" in text
        assert f"scope {READ}\n" in text
        assert f"scope {example_module.WRITE}: not in OAUTH2_PROVIDER" in text
        assert "skipped  tests.example_module.unauthenticated_module" in text
        assert "skipped  tests.example_module.raising_module: the hook raised an exception" in text
        assert [module.id for module in get_registry().mounted] == ["board", "example"]
