"""Bearer-only authentication for the bridge API.

Tokens are django-oauth-toolkit access tokens, looked up by their stored
checksum. Session cookies are never consulted. An expired or unknown token
is a 401. A live token that lacks the route's scopes is a 403
``insufficient_scope``. A user who lacks the route's Alliance Auth
permissions is a 403 ``permission_denied``.
"""

from __future__ import annotations

import hashlib

from django.http import HttpRequest
from ninja.errors import HttpError
from ninja.security import HttpBearer
from oauth2_provider.models import get_access_token_model


class DesktopBearer(HttpBearer):
    """Validate a DOT access token and require every listed scope.

    ``permissions`` are Alliance Auth permission names (``app.codename``)
    the token's user must also hold. Module routes always pass them: a
    scope limits what the client may do, a permission limits what the user
    may do, and a request needs both.
    """

    def __init__(self, scopes: list[str], *, permissions: list[str] | tuple[str, ...] = ()) -> None:
        if not scopes:
            raise ValueError("a bridge route must name at least one scope")
        if isinstance(permissions, str):
            raise TypeError("permissions must be a list of permission names, not a string")
        self.scopes = list(scopes)
        self.permissions = tuple(permissions)
        super().__init__()

    def authenticate(self, request: HttpRequest, token: str):
        # Query-string tokens are ignored because this class only receives the
        # Authorization header value. Reject anything that is not a single
        # token (no spaces) so a pasted header cannot smuggle a second scheme.
        if not token or any(ch.isspace() for ch in token):
            return None

        access_token_model = get_access_token_model()
        checksum = hashlib.sha256(token.encode("utf-8")).hexdigest()
        try:
            access = access_token_model.objects.select_related("user").get(
                token_checksum=checksum
            )
        except access_token_model.DoesNotExist:
            return None

        if access.is_expired():
            return None

        user = access.user
        if user is None or not user.is_active:
            return None

        if not access.allow_scopes(self.scopes):
            raise HttpError(403, "insufficient_scope")

        if self.permissions and not user.has_perms(self.permissions):
            raise HttpError(403, "permission_denied")

        # The view reads request.user. Ninja does not set it from the token,
        # and AuthenticationMiddleware may already have set it from a session
        # cookie. The token user wins; the cookie is not a credential here.
        request.user = user
        return access
