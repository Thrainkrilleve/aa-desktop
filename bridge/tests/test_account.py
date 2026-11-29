"""Linked characters on GET /me.

The bridge's own tests have no Alliance Auth profile, so the HTTP response
is an empty list. The helper is also exercised with stand-in objects that
look like CharacterOwnership rows, including a field that must not be copied.
"""

from types import SimpleNamespace

from aa_desktop_bridge.account import linked_characters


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
