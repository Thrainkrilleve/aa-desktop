"""django-ninja API mounted at ``/api/desktop/v1/``.

OpenAPI and the interactive docs are off. This API is not a browser origin,
so there is no CORS configuration.

The API is built once, when the URLconf is first loaded: the bridge's own
routes, then each module from ``desktop_module_hook`` that passes the checks
in :mod:`aa_desktop_bridge.modules`, mounted at ``modules/<id>/``.
"""

from __future__ import annotations

import threading
from collections.abc import Iterable

from django.http import HttpRequest, HttpResponse
from ninja import NinjaAPI, Schema

from .account import account_summary
from .adapters import registered_module_hooks, registered_packages
from .auth import DesktopBearer
from .discovery import discovery_document
from .intel import collect_bridges
from .launcher import links_as_dicts, visible_links
from .modules import ModuleRegistry, load_modules
from .scopes import DESKTOP_CORE

_core = DesktopBearer([DESKTOP_CORE])


class ScopeOut(Schema):
    name: str
    description: str


class DiscoveryModuleOut(Schema):
    id: str
    name: str
    version: str
    scopes: list[str]


class DiscoveryOut(Schema):
    api: str
    api_version: int
    api_versions: list[int]
    client_id: str | None
    issuer_path: str
    authorization_endpoint_path: str
    token_endpoint_path: str
    jwks_uri_path: str
    scopes: list[ScopeOut]
    modules: list[DiscoveryModuleOut]
    services: dict[str, str]
    signature: str | None
    signature_scheme: str
    signature_enforced: bool
    site_name: str | None


class CharacterOut(Schema):
    character_id: int | None
    character_name: str | None
    corporation_name: str | None
    alliance_name: str | None


class LinkedCharacterOut(Schema):
    character_id: int
    character_name: str
    corporation_id: int | None
    corporation_name: str | None
    corporation_ticker: str | None
    alliance_id: int | None
    alliance_name: str | None
    alliance_ticker: str | None
    is_main: bool


class NamedGroupOut(Schema):
    id: int | None
    name: str


class MeOut(Schema):
    user_id: int
    username: str
    main_character: CharacterOut | None
    characters: list[LinkedCharacterOut]
    state: str | None
    groups: list[str]
    auth_groups: list[NamedGroupOut]
    smart_groups: list[NamedGroupOut]
    permissions: list[str]
    is_staff: bool
    is_superuser: bool
    scopes: list[str]
    modules_available: list[str]


class LauncherLinkOut(Schema):
    id: str
    kind: str
    label: str
    url_name: str
    path: str
    order: int
    count: int | None


class PackageOut(Schema):
    """Reserved. This phase returns an empty list."""

    id: str
    version: str


class ModuleScopeOut(Schema):
    name: str
    description: str
    granted: bool


class ModuleOut(Schema):
    id: str
    name: str
    version: str
    path: str
    scopes: list[ModuleScopeOut]


class ModulesOut(Schema):
    links: list[LauncherLinkOut]
    modules: list[ModuleOut]
    packages: list[PackageOut]


class IntelBridgeOut(Schema):
    from_name: str
    to_name: str
    source: str


class IntelBridgesOut(Schema):
    bridges: list[IntelBridgeOut]
    error: str | None
    scopes_needed: list[str]


def _no_store(response: HttpResponse) -> None:
    response["Cache-Control"] = "no-store"
    response["X-Content-Type-Options"] = "nosniff"
    response["Referrer-Policy"] = "no-referrer"


def _token_scopes(token) -> set[str]:
    return set(token.scope.split()) if token is not None and token.scope else set()


def build_api(
    hooks: Iterable[object] | None = None,
    *,
    urls_namespace: str = "aa_desktop_bridge",
) -> tuple[NinjaAPI, ModuleRegistry]:
    """Build the API and mount the modules that pass the checks.

    ``hooks`` overrides the Alliance Auth registry; tests pass fakes.
    """

    registry = load_modules(registered_module_hooks() if hooks is None else hooks)
    api = NinjaAPI(
        title="AA Desktop Bridge",
        urls_namespace=urls_namespace,
        auth=None,
        docs_url=None,
        openapi_url=None,
    )

    @api.get("/discovery", response=DiscoveryOut, auth=None)
    def discovery(request: HttpRequest, response: HttpResponse):
        _no_store(response)
        return discovery_document(registry)

    @api.get("/me", response=MeOut, auth=_core)
    def me(request: HttpRequest, response: HttpResponse):
        _no_store(response)
        summary = account_summary(request.user)
        summary["scopes"] = sorted(_token_scopes(request.auth))
        summary["modules_available"] = [
            module.id for module in registry.available_to(request.user)
        ]
        return summary

    @api.get("/intel/bridges", response=IntelBridgesOut, auth=_core)
    def intel_bridges(request: HttpRequest, response: HttpResponse):
        _no_store(response)
        return collect_bridges(request.user)

    @api.get("/modules", response=ModulesOut, auth=_core)
    def modules(request: HttpRequest, response: HttpResponse):
        _no_store(response)
        granted = _token_scopes(request.auth)
        return {
            "links": links_as_dicts(visible_links(request)),
            "modules": [
                {
                    "id": module.id,
                    "name": module.name,
                    "version": module.version,
                    "path": f"modules/{module.id}/",
                    "scopes": [
                        {"name": name, "description": description, "granted": name in granted}
                        for name, description in sorted(module.scopes.items())
                    ],
                }
                for module in registry.available_to(request.user)
            ],
            "packages": registered_packages(),
        }

    for module in list(registry.mounted):
        try:
            api.add_router(f"/modules/{module.id}/", module.router)
        except Exception as error:  # e.g. a router already attached elsewhere
            registry.mounted.remove(module)
            registry.skip(module.id, f"the router could not be mounted ({type(error).__name__})")

    return api, registry


_built: tuple[NinjaAPI, ModuleRegistry] | None = None
_lock = threading.Lock()


def get_api() -> NinjaAPI:
    return _get()[0]


def get_registry() -> ModuleRegistry:
    return _get()[1]


def _get() -> tuple[NinjaAPI, ModuleRegistry]:
    global _built
    with _lock:
        if _built is None:
            _built = build_api()
        return _built
