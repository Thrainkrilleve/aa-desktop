"""Linked characters on GET /me.

The bridge's own tests have no Alliance Auth profile, so the HTTP response
is an empty list. The helper is also exercised with stand-in objects that
look like CharacterOwnership rows, including a field that must not be copied.
"""

from types import SimpleNamespace

import sys
import types

from aa_desktop_bridge.account import account_summary, linked_characters


def _character(**values):
    defaults = dict(
        character_id=100,
        character_name="Pilot One",
        corporation_id=200,
        corporation_name="Example Corp",
        corporation_ticker="EXC",
        alliance_id=300,
        alliance_name="Example Alliance",
        alliance_ticker="EXA",
        owner_hash="do-not-copy",
    )
    defaults.update(values)
    return SimpleNamespace(**defaults)


def test_linked_characters_mark_the_main_and_omit_secrets():
    main = _character()
    alt = _character(
        character_id=101,
        character_name="Pilot Two",
        corporation_id=201,
        corporation_name="Other Corp",
        corporation_ticker="OTH",
        alliance_id=None,
        alliance_name=None,
        alliance_ticker=None,
    )
    user = SimpleNamespace(
        profile=SimpleNamespace(main_character=main),
        character_ownerships=[
            SimpleNamespace(character=alt),
            SimpleNamespace(character=main),
            SimpleNamespace(character=main),
        ],
    )

    rows = linked_characters(user)
    assert [row["character_id"] for row in rows] == [100, 101]
    assert rows[0]["is_main"] is True
    assert rows[0]["corporation_name"] == "Example Corp"
    assert rows[0]["alliance_ticker"] == "EXA"
    assert rows[1]["is_main"] is False
    assert rows[1]["alliance_id"] is None
    assert all("owner_hash" not in row for row in rows)


def test_a_user_without_ownerships_has_no_characters():
    user = SimpleNamespace(profile=None)
    assert linked_characters(user) == []


def test_account_summary_reports_staff_and_core_groups():
    members = SimpleNamespace(pk=7, name="Members")
    directors = SimpleNamespace(pk=8, name="Directors")
    user = SimpleNamespace(
        pk=1,
        profile=None,
        is_staff=True,
        is_superuser=False,
        groups=[directors, members],
        get_username=lambda: "pilot",
        get_all_permissions=lambda: {"auth.view_group"},
    )
    summary = account_summary(user)
    assert summary["is_staff"] is True
    assert summary["is_superuser"] is False
    assert summary["groups"] == ["Directors", "Members"]
    assert summary["auth_groups"] == [
        {"id": 8, "name": "Directors"},
        {"id": 7, "name": "Members"},
    ]
    assert summary["smart_groups"] == []
    assert summary["main_character"] is None
    assert summary["state"] is None
    assert "filters" not in str(summary["auth_groups"])


def test_smart_groups_are_only_this_users_names(monkeypatch):
    class Row:
        def __init__(self, pk, name, include=True):
            self.pk = pk
            self.include_in_updates = include
            self.group = SimpleNamespace(name=name)
            self.filters = {"secret": "do-not-copy"}

    class Manager:
        def filter(self, **kwargs):
            assert "group__in" in kwargs
            return [Row(3, "Doctrine"), Row(4, "Paused", include=False)]

        def select_related(self, *args):
            return self

    class SmartGroup:
        objects = Manager()

    models = types.ModuleType("securegroups.models")
    models.SmartGroup = SmartGroup
    package = types.ModuleType("securegroups")
    monkeypatch.setitem(sys.modules, "securegroups", package)
    monkeypatch.setitem(sys.modules, "securegroups.models", models)
    user = SimpleNamespace(
        pk=1,
        profile=None,
        is_staff=False,
        is_superuser=False,
        groups=[SimpleNamespace(pk=1, name="Doctrine")],
        get_username=lambda: "pilot",
        get_all_permissions=lambda: set(),
    )
    summary = account_summary(user)
    assert summary["smart_groups"] == [{"id": 3, "name": "Doctrine"}]
    assert "secret" not in str(summary)
    assert "filters" not in summary["smart_groups"][0]
