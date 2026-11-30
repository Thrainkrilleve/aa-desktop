import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).parent))

from read_version import check_bridge, check_desktop, table_version  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent


def test_package_table_ignores_later_versions():
    text = """
[package]
name = "aa-desktop"
version = "0.2.0"

[dependencies]
serde = { version = "1" }
"""
    assert table_version(text, "[package]") == "0.2.0"


def test_project_table_reads_pyproject_version():
    text = """
[build-system]
requires = ["setuptools>=68"]

[project]
name = "aa-desktop-bridge"
version = "0.2.0"

[project.optional-dependencies]
dev = ["pytest>=8"]
"""
    assert table_version(text, "[project]") == "0.2.0"


def test_comments_and_single_quotes():
    text = "[package]\nversion = '1.2.3'  # release\n"
    assert table_version(text, "[package]") == "1.2.3"


def test_missing_version_is_an_error():
    with pytest.raises(SystemExit, match="no version"):
        table_version("[package]\nname = \"aa\"\n", "[package]")


def test_repo_desktop_tag_matches_0_4_1():
    assert check_desktop(ROOT, "v0.4.1") == "0.4.1"
    with pytest.raises(SystemExit, match="does not match"):
        check_desktop(ROOT, "v0.1.0")


def test_repo_bridge_tag_matches_pyproject():
    version = table_version(
        (ROOT / "bridge/pyproject.toml").read_text(encoding="utf-8"), "[project]"
    )
    assert check_bridge(ROOT, "bridge-v" + version) == version
    with pytest.raises(SystemExit, match="does not match"):
        check_bridge(ROOT, "v" + version)
