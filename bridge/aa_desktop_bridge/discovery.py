"""Public discovery document.

The desktop client joins these paths onto the server origin the user
confirmed. This view must not echo the request Host, and it must not claim
that a publisher-key signature was checked. Mounted modules and their
scopes are listed so the client can tell which ones this server has; which
of them a user may use is in the authenticated ``/modules``.
``signature_enforced`` stays false until a later phase verifies an Ed25519 signature. A client that sees
``true`` from a newer bridge and cannot verify the signature is required to
refuse the document.
"""

from __future__ import annotations

from django.conf import settings

from .modules import ModuleRegistry
from .scopes import SCOPE_DESCRIPTIONS


def discovery_document(registry: ModuleRegistry | None = None) -> dict:
    client_id = _client_id()
    module_scopes = registry.scope_descriptions() if registry is not None else {}
    scopes = [
        {"name": name, "description": description}
        for name, description in {**SCOPE_DESCRIPTIONS, **module_scopes}.items()
    ]
    modules = [
        {
            "id": module.id,
            "name": module.name,
            "version": module.version,
            "scopes": sorted(module.scopes),
        }
        for module in (registry.mounted if registry is not None else [])
    ]
    return {
        "api": "aa-desktop-bridge",
        "api_version": 1,
        "api_versions": [1],
        "client_id": client_id,
        "issuer_path": "/o",
        "authorization_endpoint_path": "/o/authorize/",
        "token_endpoint_path": "/o/token/",
        "jwks_uri_path": "/o/.well-known/jwks.json",
        "scopes": scopes,
        "modules": modules,
        "services": {},
        "signature": None,
        "signature_scheme": "ed25519",
        "signature_enforced": False,
        "site_name": site_name(),
    }


def site_name() -> str | None:
    """Alliance Auth's site name, when configured.

    The desktop client uses this to label a server. When it is unset the
    client uses the hostname the user typed. The request Host is not read.
    """

    value = getattr(settings, "SITE_NAME", None)
    if not isinstance(value, str):
        return None
    value = " ".join(value.split())
    if not value or len(value) > 80 or "<" in value or ">" in value:
        return None
    return value


def _client_id() -> str | None:
    value = getattr(settings, "AA_DESKTOP_OIDC_CLIENT_ID", None)
    if not isinstance(value, str):
        return None
    value = value.strip()
    if not value:
        return None
    return value
