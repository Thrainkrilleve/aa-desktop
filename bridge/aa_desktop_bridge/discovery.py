"""Public discovery document.

The desktop client joins these paths onto the server origin the user
confirmed. This view must not echo the request Host, and it must not claim
that a publisher-key signature was checked. ``signature_enforced`` stays
false until a later phase verifies an Ed25519 signature. A client that sees
``true`` from a newer bridge and cannot verify the signature is required to
refuse the document.
"""

from __future__ import annotations

from django.conf import settings

from .scopes import SCOPE_DESCRIPTIONS


def discovery_document() -> dict:
    client_id = _client_id()
    scopes = [
        {"name": name, "description": description}
        for name, description in SCOPE_DESCRIPTIONS.items()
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
        "services": {},
        "signature": None,
        "signature_scheme": "ed25519",
        "signature_enforced": False,
    }


def _client_id() -> str | None:
    value = getattr(settings, "AA_DESKTOP_OIDC_CLIENT_ID", None)
    if not isinstance(value, str):
        return None
    value = value.strip()
    if not value:
        return None
    return value
