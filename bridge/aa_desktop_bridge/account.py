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
        "state": _state_name(profile),
        "groups": sorted(user.groups.values_list("name", flat=True)),
        "permissions": sorted(user.get_all_permissions()),
    }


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


def _text(value) -> str | None:
    if value is None:
        return None
    text = str(value).strip()
    return text or None
