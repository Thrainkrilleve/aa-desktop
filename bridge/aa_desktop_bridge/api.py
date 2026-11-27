"""django-ninja API mounted at ``/api/desktop/v1/``.

OpenAPI and the interactive docs are off. This API is not a browser origin,
so there is no CORS configuration.
"""

from __future__ import annotations

from django.http import HttpRequest, HttpResponse
from ninja import NinjaAPI, Schema

from .account import account_summary
from .adapters import registered_packages
from .auth import DesktopBearer
from .discovery import discovery_document
from .launcher import links_as_dicts, visible_links
from .scopes import DESKTOP_CORE

api = NinjaAPI(
    title="AA Desktop Bridge",
    urls_namespace="aa_desktop_bridge",
    auth=None,
    docs_url=None,
    openapi_url=None,
)

_core = DesktopBearer([DESKTOP_CORE])


class ScopeOut(Schema):
    name: str
    description: str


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
    services: dict[str, str]
    signature: str | None
    signature_scheme: str
    signature_enforced: bool


class CharacterOut(Schema):
    character_id: int | None
    character_name: str | None
    corporation_name: str | None
    alliance_name: str | None


class MeOut(Schema):
    user_id: int
    username: str
    main_character: CharacterOut | None
    state: str | None
    groups: list[str]
    permissions: list[str]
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


class ModulesOut(Schema):
    links: list[LauncherLinkOut]
    packages: list[PackageOut]


def _no_store(response: HttpResponse) -> None:
    response["Cache-Control"] = "no-store"
    response["X-Content-Type-Options"] = "nosniff"
    response["Referrer-Policy"] = "no-referrer"


@api.get("/discovery", response=DiscoveryOut, auth=None)
def discovery(request: HttpRequest, response: HttpResponse):
    _no_store(response)
    return discovery_document()


@api.get("/me", response=MeOut, auth=_core)
def me(request: HttpRequest, response: HttpResponse):
    _no_store(response)
    summary = account_summary(request.user)
    token = request.auth
    summary["scopes"] = sorted(token.scope.split()) if token and token.scope else []
    # Populated when module descriptors exist. The launcher list is separate.
    summary["modules_available"] = []
    return summary


@api.get("/modules", response=ModulesOut, auth=_core)
def modules(request: HttpRequest, response: HttpResponse):
    _no_store(response)
    return {
        "links": links_as_dicts(visible_links(request)),
        "packages": registered_packages(),
    }
