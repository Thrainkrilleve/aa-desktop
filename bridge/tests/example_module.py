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

BOARD_READ = "desktop.board.read"
BOARD_WRITE = "desktop.board.write"
BOARD_UPLOAD_PERMISSION = ("auth.view_group",)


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


board_router = Router()


@board_router.get("leaderboard", auth=DesktopBearer([BOARD_READ]))
def leaderboard(request):
    """Read view. The module floor is empty, so any signed-in user may call it."""

    return {"rows": ["alpha", "beta"]}


@board_router.post(
    "upload", auth=DesktopBearer([BOARD_WRITE], permissions=BOARD_UPLOAD_PERMISSION)
)
def upload(request):
    return {"ok": True}


def board_module():
    """A module with no permission floor and one privileged route.

    This is the shape used by a native read view (a leaderboard, a personal
    stats page) that every signed-in user should see, while upload stays
    behind an Alliance Auth permission.
    """

    return DesktopModule(
        id="board",
        name="Board",
        version="1.0.0",
        scopes={
            BOARD_READ: "See the board.",
            BOARD_WRITE: "Upload to the board.",
        },
        required_permissions=(),
        router=board_router,
    )


HOOKS = [example_module, board_module, unauthenticated_module, raising_module]
