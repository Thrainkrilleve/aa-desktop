"""Module-owned API routes, registered through ``desktop_module_hook``.

An Alliance Auth app that wants routes for the desktop client registers a
hook that returns a :class:`DesktopModule`::

    from allianceauth import hooks
    from ninja import Router
    from aa_desktop_bridge.auth import DesktopBearer
    from aa_desktop_bridge.modules import DesktopModule

    SCOPE = "desktop.example.read"
    PERMISSIONS = ("example.basic_access",)
    router = Router()

    @router.get("items", auth=DesktopBearer([SCOPE], permissions=PERMISSIONS))
    def items(request):
        ...

    @hooks.register("desktop_module_hook")
    def register_desktop_module():
        return DesktopModule(
            id="example",
            name="Example",
            version="1.0.0",
            scopes={SCOPE: "See your example items."},
            required_permissions=PERMISSIONS,
            router=router,
        )

The bridge mounts the router at ``/api/desktop/v1/modules/<id>/``. It checks
each descriptor before mounting and skips (and logs) any that fails; a module
is mounted whole or not at all. The rules:

* ``id`` matches ``[a-z][a-z0-9-]{1,31}`` and is not reserved. Two hooks that
  claim the same id are both skipped.
* Every scope is ``desktop.<id>`` or ``desktop.<id>.<name>``, so a module can
  neither claim ``desktop.core`` nor another module's scopes.
* ``required_permissions`` is the floor for the whole module. It may be empty.
  An empty floor means any active signed-in user is offered the module and may
  call routes that do not add permissions of their own. A non-empty floor is
  still required on every route, and a user without all of those permissions
  is not offered the module.
* Every route authenticates with :class:`DesktopBearer` only (no session or
  other auth beside it) and names only the module's own scopes. A route must
  require every permission in the floor and may require more (an upload or
  admin route, for example). The extra names are enforced on that route only.
* The router is flat (no nested routers), and route paths do not start with
  the names the bridge keeps for itself under a module (``package``,
  ``openapi.json``).

These checks catch mistakes. A module is still server code the admin chose to
install; it is not a sandbox.

The admin registers each module scope in ``OAUTH2_PROVIDER["SCOPES"]``, like
``desktop.core``. A scope that is not registered cannot be granted, so its
routes answer 403 until it is. ``manage.py desktop_modules`` lists mounted and
skipped modules and unregistered scopes.
"""

from __future__ import annotations

import logging
import re
from collections.abc import Iterable, Mapping
from dataclasses import dataclass, field

from ninja import Router
from ninja.constants import NOT_SET

from .auth import DesktopBearer

logger = logging.getLogger(__name__)

MODULE_ID_RE = re.compile(r"^[a-z][a-z0-9-]{1,31}$")
RESERVED_IDS = frozenset({"bridge", "core", "desktop", "generic"})
RESERVED_FIRST_SEGMENTS = frozenset({"package", "openapi.json"})

_SCOPE_SUFFIX_RE = re.compile(r"^[a-z][a-z0-9_-]{0,31}$")
_PERMISSION_RE = re.compile(r"^[A-Za-z0-9_]+\.[A-Za-z0-9_]+$")
_VERSION_RE = re.compile(r"^[0-9A-Za-z][0-9A-Za-z.+-]{0,31}$")
_NAME_MAX = 64
_DESCRIPTION_MAX = 200
_MAX_SCOPES = 16


@dataclass(frozen=True)
class DesktopModule:
    """What a ``desktop_module_hook`` returns."""

    id: str
    name: str
    version: str
    scopes: Mapping[str, str]
    router: Router
    required_permissions: tuple[str, ...] = ()


@dataclass(frozen=True)
class SkippedModule:
    source: str
    reason: str


@dataclass
class ModuleRegistry:
    mounted: list[DesktopModule] = field(default_factory=list)
    skipped: list[SkippedModule] = field(default_factory=list)

    def scope_descriptions(self) -> dict[str, str]:
        return {
            name: description
            for module in self.mounted
            for name, description in module.scopes.items()
        }

    def skip(self, source: str, reason: str) -> None:
        logger.warning("desktop module from %s was not mounted: %s", source, reason)
        self.skipped.append(SkippedModule(source=source, reason=reason))

    def available_to(self, user) -> list[DesktopModule]:
        return [
            module
            for module in self.mounted
            if user.is_active and user.has_perms(module.required_permissions)
        ]


class ModuleRefused(Exception):
    """A descriptor that breaks a rule. The message says which."""


def check_module(module: object) -> DesktopModule:
    """Return ``module`` if it may be mounted; raise :class:`ModuleRefused` otherwise."""

    if not isinstance(module, DesktopModule):
        raise ModuleRefused("the hook did not return a DesktopModule")

    if not isinstance(module.id, str) or not MODULE_ID_RE.fullmatch(module.id):
        raise ModuleRefused("id must match [a-z][a-z0-9-]{1,31}")
    if module.id in RESERVED_IDS:
        raise ModuleRefused(f"id {module.id!r} is reserved")

    if not _plain_text(module.name, _NAME_MAX):
        raise ModuleRefused("name must be 1 to 64 characters of plain text")
    if not isinstance(module.version, str) or not _VERSION_RE.fullmatch(module.version):
        raise ModuleRefused("version must be a short version string")

    scopes = _check_scopes(module)
    permissions = _check_permissions(module)
    _check_router(module, scopes, permissions)
    return module


def _check_scopes(module: DesktopModule) -> set[str]:
    if not isinstance(module.scopes, Mapping) or not module.scopes:
        raise ModuleRefused("a module must declare at least one scope")
    if len(module.scopes) > _MAX_SCOPES:
        raise ModuleRefused(f"a module may declare at most {_MAX_SCOPES} scopes")
    own = f"desktop.{module.id}"
    for name, description in module.scopes.items():
        if not isinstance(name, str):
            raise ModuleRefused("scope names must be strings")
        if name != own:
            prefix = own + "."
            if not name.startswith(prefix) or not _SCOPE_SUFFIX_RE.fullmatch(name[len(prefix):]):
                raise ModuleRefused(f"scope {name!r} must be {own} or {own}.<name>")
        if not _plain_text(description, _DESCRIPTION_MAX):
            raise ModuleRefused(f"scope {name!r} needs a plain-text description up to 200 characters")
    return set(module.scopes)


def _check_permissions(module: DesktopModule) -> set[str]:
    permissions = module.required_permissions
    if isinstance(permissions, str) or not isinstance(permissions, (tuple, list)):
        raise ModuleRefused("required_permissions must be a tuple of permission names")
    # An empty tuple is the open floor: any active signed-in user. Routes may
    # still name extra permissions of their own.
    for permission in permissions:
        if not isinstance(permission, str) or not _PERMISSION_RE.fullmatch(permission):
            raise ModuleRefused(f"permission {permission!r} must look like app_label.codename")
    return set(permissions)


def _check_router(module: DesktopModule, scopes: set[str], permissions: set[str]) -> None:
    router = module.router
    if not isinstance(router, Router):
        raise ModuleRefused("router must be a ninja Router")
    if getattr(router, "_routers", None):
        raise ModuleRefused("nested routers are not supported; use one flat router")

    operations = 0
    for path, path_view in router.path_operations.items():
        first = path.strip("/").split("/", 1)[0]
        if first in RESERVED_FIRST_SEGMENTS:
            raise ModuleRefused(f"route {path!r} uses a path the bridge keeps for itself")
        for operation in path_view.operations:
            operations += 1
            auth = operation.auth_param
            if auth is NOT_SET:
                auth = router.auth
            _check_auth(path, auth, scopes, permissions)
    if operations == 0:
        raise ModuleRefused("the router has no routes")


def _check_auth(path: str, auth: object, scopes: set[str], permissions: set[str]) -> None:
    if auth is NOT_SET or auth is None:
        raise ModuleRefused(f"route {path!r} has no authentication")
    callbacks = list(auth) if isinstance(auth, (list, tuple)) else [auth]
    if not callbacks:
        raise ModuleRefused(f"route {path!r} has no authentication")
    for callback in callbacks:
        # Ninja tries auth callbacks in turn and accepts the first that
        # passes, so a second, weaker one would be a way around the bearer.
        if not isinstance(callback, DesktopBearer):
            raise ModuleRefused(f"route {path!r} must authenticate with DesktopBearer only")
        if not set(callback.scopes) <= scopes:
            raise ModuleRefused(f"route {path!r} names a scope the module did not declare")
        route_permissions = set(callback.permissions)
        if not permissions <= route_permissions:
            raise ModuleRefused(
                f"route {path!r} must require all of the module's required_permissions"
            )
        for extra in route_permissions - permissions:
            if not _PERMISSION_RE.fullmatch(extra):
                raise ModuleRefused(
                    f"route {path!r} permission {extra!r} must look like app_label.codename"
                )


def _plain_text(value: object, limit: int) -> bool:
    if not isinstance(value, str):
        return False
    text = value.strip()
    if not text or len(text) > limit:
        return False
    if "<" in text or ">" in text:
        return False
    return not any(ord(ch) < 32 or ord(ch) == 127 for ch in text)


def load_modules(hooks: Iterable[object]) -> ModuleRegistry:
    """Call each hook and keep the descriptors that pass :func:`check_module`."""

    registry = ModuleRegistry()
    candidates: list[tuple[str, DesktopModule]] = []
    for hook in hooks:
        source = _source(hook)
        try:
            produced = hook() if callable(hook) else hook
            candidates.append((source, check_module(produced)))
        except ModuleRefused as refusal:
            registry.skip(source, str(refusal))
        except Exception:
            logger.exception("desktop module hook %s failed", source)
            registry.skip(source, "the hook raised an exception")

    counts: dict[str, int] = {}
    for _, module in candidates:
        counts[module.id] = counts.get(module.id, 0) + 1
    for source, module in candidates:
        if counts[module.id] > 1:
            registry.skip(source, f"more than one hook claims the id {module.id!r}")
        else:
            registry.mounted.append(module)
    registry.mounted.sort(key=lambda module: module.id)
    return registry


def _source(hook: object) -> str:
    module = getattr(hook, "__module__", None) or type(hook).__module__
    name = getattr(hook, "__qualname__", None) or type(hook).__qualname__
    return f"{module}.{name}"
