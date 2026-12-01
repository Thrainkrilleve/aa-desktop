import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

from changelog_notes import changelog_section, notes_for_release  # noqa: E402

SAMPLE = """# Changelog

## [Unreleased]

### Added
- Access control for this pull request.

## [0.2.0] - 2026-11-29

### Added
- Command Deck and native Pilot Stats.
- Signed updater.

## [0.1.0] - 2026-11-28

### Added
- Initial bridge and desktop app.
"""


def test_section_stops_at_the_next_heading():
    assert changelog_section(SAMPLE, "0.2.0") == (
        "### Added\n- Command Deck and native Pilot Stats.\n- Signed updater."
    )
    assert "0.1.0" not in changelog_section(SAMPLE, "0.2.0")
    assert changelog_section(SAMPLE, "9.9.9") is None


def test_missing_section_uses_the_tag_message():
    assert notes_for_release(SAMPLE, "9.9.9", "From the tag.\n") == "From the tag."
    assert notes_for_release("", "0.2.0", "   ") == "AA Desktop 0.2.0"
    assert "Signed updater." in notes_for_release(SAMPLE, "0.2.0", "ignored")


def test_repo_changelog_has_the_shipped_versions():
    text = (Path(__file__).resolve().parent.parent / "CHANGELOG.md").read_text(encoding="utf-8")
    assert changelog_section(text, "Unreleased") is None
    for version in ("0.8.1", "0.8.0", "0.7.1", "0.7.0", "0.6.0", "0.5.1", "0.5.0", "0.4.3", "0.4.2", "0.4.1", "0.4.0", "0.3.2", "0.3.1", "0.3.0", "0.2.0", "0.1.0"):
        body = changelog_section(text, version)
        assert body
        assert body.startswith("###")
