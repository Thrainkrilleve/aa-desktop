"""Account summary for ``GET /me``.

Alliance Auth's profile (main character, state) is read when the attribute
exists. A stock Django user, which is what the bridge's own tests use,
simply reports no character and no state.
"""

from __future__ import annotations


def account_summary(user) -> dict:
    profile = _profile(user)
    return {
        "user_id": user.pk,
        "username": user.get_username(),
        "main_character": _character(profile),
        "characters": linked_characters(user, profile),
        "state": _state_name(profile),
        "groups": _group_names(user),
        "auth_groups": _auth_groups(user),
        "smart_groups": _smart_groups(user),
        "permissions": _permissions(user),
        "is_staff": bool(getattr(user, "is_staff", False)),
        "is_superuser": bool(getattr(user, "is_superuser", False)),
    }


def linked_characters(user, profile=None) -> list[dict]:
    """Characters linked to the account, when Alliance Auth provides them.

    Each entry is the character id and name, corporation and alliance id,
    name and ticker, and whether it is the main. Ownership hashes and other
    credential-like fields are not copied. A user with no such relation
    (the bridge's own tests, for example) gets an empty list.
    """

    if profile is None:
        profile = _profile(user)
    main_id = _main_character_id(profile)
    rows = _ownerships(user)
    characters = []
    seen = set()
    for ownership in rows:
        record = _linked(getattr(ownership, "character", None), main_id)
        if record is None or record["character_id"] in seen:
            continue
        seen.add(record["character_id"])
        characters.append(record)
    characters.sort(key=lambda item: (not item["is_main"], item["character_name"].lower()))
    return characters


def _profile(user):
    try:
        return user.profile
    except Exception:
        return None


def _character(profile) -> dict | None:
    if profile is None:
        return None
    try:
        character = profile.main_character
    except Exception:
        return None
    if character is None:
        return None
    character_id = getattr(character, "character_id", None)
    if character_id is not None:
        try:
            character_id = int(character_id)
        except (TypeError, ValueError):
            character_id = None
    return {
        "character_id": character_id,
        "character_name": _text(getattr(character, "character_name", None)),
        "corporation_name": _text(getattr(character, "corporation_name", None)),
        "alliance_name": _text(getattr(character, "alliance_name", None)),
    }


def _state_name(profile) -> str | None:
    if profile is None:
        return None
    try:
        state = profile.state
    except Exception:
        return None
    if state is None:
        return None
    return _text(getattr(state, "name", None))


def _ownerships(user):
    relation = getattr(user, "character_ownerships", None)
    if relation is None:
        return []
    try:
        queryset = relation.select_related("character")
    except Exception:
        queryset = relation
    try:
        return list(queryset.all() if hasattr(queryset, "all") else queryset)
    except Exception:
        return []


def _linked(character, main_id: int | None) -> dict | None:
    character_id = _character_id(character)
    name = _text(getattr(character, "character_name", None)) if character is not None else None
    if character_id is None or not name:
        return None
    return {
        "character_id": character_id,
        "character_name": name,
        "corporation_id": _optional_int(getattr(character, "corporation_id", None)),
        "corporation_name": _text(getattr(character, "corporation_name", None)),
        "corporation_ticker": _text(getattr(character, "corporation_ticker", None)),
        "alliance_id": _optional_int(getattr(character, "alliance_id", None)),
        "alliance_name": _text(getattr(character, "alliance_name", None)),
        "alliance_ticker": _text(getattr(character, "alliance_ticker", None)),
        "is_main": main_id is not None and character_id == main_id,
    }


def _main_character_id(profile) -> int | None:
    if profile is None:
        return None
    try:
        return _character_id(profile.main_character)
    except Exception:
        return None


def _character_id(character) -> int | None:
    if character is None:
        return None
    return _optional_int(getattr(character, "character_id", None))


def _optional_int(value) -> int | None:
    if value is None or isinstance(value, bool):
        return None
    try:
        return int(value)
    except (TypeError, ValueError):
        return None


def _group_names(user) -> list[str]:
    return [group["name"] for group in _auth_groups(user)]


def _auth_groups(user) -> list[dict]:
    """Django groups on this account: id and name only."""

    rows = []
    for group in _iter_groups(user):
        name = _text(getattr(group, "name", None))
        if not name:
            continue
        rows.append({"id": _optional_int(getattr(group, "pk", None)), "name": name})
    rows.sort(key=lambda item: item["name"].lower())
    return rows


def _iter_groups(user):
    groups = getattr(user, "groups", None)
    if groups is None:
        return []
    try:
        if hasattr(groups, "all"):
            return list(groups.all())
        return list(groups)
    except Exception:
        return []


def _permissions(user) -> list[str]:
    try:
        return sorted(user.get_all_permissions())
    except Exception:
        return []


def _smart_groups(user) -> list[dict]:
    """This user's securegroups memberships, when that app is installed.

    Only id and name. Filter configuration and other members are not copied.
    A missing app, or a query that fails, is an empty list.
    """

    try:
        from securegroups.models import SmartGroup
    except Exception:
        return []
    groups = getattr(user, "groups", None)
    if groups is None:
        return []
    try:
        group_qs = groups.all() if hasattr(groups, "all") else groups
        rows = SmartGroup.objects.filter(group__in=group_qs)
        if hasattr(rows, "select_related"):
            rows = rows.select_related("group")
        rows = list(rows)
    except Exception:
        return []
    found = []
    for row in rows:
        if getattr(row, "include_in_updates", True) is False:
            continue
        group = getattr(row, "group", None)
        name = _text(getattr(group, "name", None) or getattr(row, "name", None))
        if not name:
            continue
        found.append({"id": _optional_int(getattr(row, "pk", None)), "name": name})
    found.sort(key=lambda item: item["name"].lower())
    return found


def _text(value) -> str | None:
    if value is None:
        return None
    text = str(value).strip()
    return text or None
