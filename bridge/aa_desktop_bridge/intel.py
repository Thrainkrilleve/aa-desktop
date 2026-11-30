"""Ansiblex jump bridges learned from the user's EVE tokens.

Alliance Auth stores those tokens in django-esi. This module never embeds a
page and never invents a corporation, alliance, or host name. A structure
counts only when ESI says it is an Ansiblex Jump Gate (type 35841) and its
name is ``Origin » Destination``.
"""

from __future__ import annotations

from collections.abc import Iterable
from typing import Any

ANSIBLEX_TYPE_ID = 35841
REQUIRED_SCOPES = (
    "esi-search.search_structures.v1",
    "esi-universe.read_structures.v1",
)
SCOPE_MESSAGE = (
    "Alliance Auth needs an EVE token with esi-search.search_structures.v1 "
    "and esi-universe.read_structures.v1 before jump bridges can sync."
)
NO_STORE_MESSAGE = (
    "This server has no EVE token store, so jump bridges cannot be synced."
)
SEARCH_TEXT = " » "


def split_gate_name(name: str) -> tuple[str, str] | None:
    """The two system names in an Ansiblex structure name, in that direction."""
    text = (name or "").strip()
    for mark in (" » ", "»"):
        if mark not in text:
            continue
        left, right = text.split(mark, 1)
        left, right = left.strip(), right.strip()
        if left and right and left.casefold() != right.casefold():
            return left, right
    return None


def bridges_from_structures(structures: Iterable[Any]) -> list[dict[str, str]]:
    """Directed gates. ``structures`` yield ``name`` and ``type_id``."""
    found: list[dict[str, str]] = []
    seen: set[tuple[str, str]] = set()
    for row in structures:
        type_id = _field(row, "type_id")
        try:
            if int(type_id) != ANSIBLEX_TYPE_ID:
                continue
        except (TypeError, ValueError):
            continue
        pair = split_gate_name(str(_field(row, "name") or ""))
        if pair is None:
            continue
        key = (pair[0].casefold(), pair[1].casefold())
        if key in seen:
            continue
        seen.add(key)
        found.append(
            {"from_name": pair[0], "to_name": pair[1], "source": "esi"}
        )
    return found


def collect_bridges(user, loader=None) -> dict[str, Any]:
    """Bridges for ``user``, or a message when ESI cannot be asked.

    ``loader`` is a test stand-in. It returns ``("ok", structures)``,
    ``("missing_scopes",)``, or ``("no_store",)``.
    """
    if loader is None:
        loader = load_from_django_esi
    status = loader(user)
    kind = status[0]
    if kind == "no_store":
        return {"bridges": [], "error": NO_STORE_MESSAGE, "scopes_needed": []}
    if kind == "missing_scopes":
        return {
            "bridges": [],
            "error": SCOPE_MESSAGE,
            "scopes_needed": list(REQUIRED_SCOPES),
        }
    return {
        "bridges": bridges_from_structures(status[1]),
        "error": None,
        "scopes_needed": [],
    }


def load_from_django_esi(user):
    try:
        from esi.models import Token
    except ImportError:
        return ("no_store",)
    try:
        tokens = list(
            Token.objects.filter(user=user).require_scopes(list(REQUIRED_SCOPES))
        )
    except Exception:
        return ("missing_scopes",)
    usable = [token for token in tokens if _token_usable(token)]
    if not usable:
        return ("missing_scopes",)
    structures = []
    for token in usable:
        structures.extend(_structures_for_token(token))
    return ("ok", structures)


def _token_usable(token) -> bool:
    check = getattr(token, "valid_access_token", None)
    if check is None:
        return True
    try:
        return bool(check())
    except Exception:
        return False


def _structures_for_token(token) -> list[Any]:
    character_id = getattr(token, "character_id", None)
    client = token.get_esi_client()
    search = client.Search.get_characters_character_id_search(
        character_id=character_id,
        categories=["structure"],
        search=SEARCH_TEXT,
    ).result()
    identifiers = []
    if isinstance(search, dict):
        identifiers = list(search.get("structure") or [])
    rows = []
    for structure_id in identifiers:
        try:
            info = client.Universe.get_universe_structures_structure_id(
                structure_id=structure_id
            ).result()
        except Exception:
            continue
        rows.append(info)
    return rows


def _field(row, name: str):
    if isinstance(row, dict):
        return row.get(name)
    return getattr(row, name, None)
