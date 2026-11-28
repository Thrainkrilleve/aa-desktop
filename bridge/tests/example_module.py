"""Fake Alliance Auth apps that register desktop modules, for the tests.

``HOOKS`` is what ``get_hooks("desktop_module_hook")`` returns when the tests
run without Alliance Auth installed (see ``conftest.py``): one good module and
several that the bridge must refuse.
"""

from ninja import Router, Schema

from aa_desktop_bridge.auth import DesktopBearer
from aa_desktop_bridge.modules import DesktopModule

READ = "desktop.example.read"
WRITE = "desktop.example.write"
PERMISSIONS = ("auth.view_group",)


class ItemsOut(Schema):
    username: str
    items: list[str]


example_router = Router()


@example_router.get(
    "items", response=ItemsOut, auth=DesktopBearer([READ], permissions=PERMISSIONS)
)
def list_items(request):
    return {"username": request.user.get_username(), "items": ["first", "second"]}


@example_router.post("items", auth=DesktopBearer([WRITE], permissions=PERMISSIONS))
def add_item(request):
    return {"ok": True}


def example_module():
    return DesktopModule(
        id="example",
        name="Example",
        version="1.0.0",
        scopes={
            READ: "See your example items.",
            WRITE: "Add example items.",
        },
        required_permissions=PERMISSIONS,
        router=example_router,
    )


def _router_without_auth():
    router = Router()

    @router.get("items")
    def items(request):
        return {"leaked": True}

    return router


def unauthenticated_module():
    return DesktopModule(
        id="unauthenticated",
        name="Unauthenticated",
        version="1.0.0",
        scopes={"desktop.unauthenticated.read": "Read."},
        required_permissions=PERMISSIONS,
        router=_router_without_auth(),
    )


def raising_module():
    raise RuntimeError("this hook is broken")


HOOKS = [example_module, unauthenticated_module, raising_module]
