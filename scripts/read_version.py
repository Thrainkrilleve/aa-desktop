"""Read a package version from Cargo.toml or pyproject.toml.

The stdlib ``tomllib`` module arrived in Python 3.11. Release runners still
ship older interpreters (Ubuntu 22.04 has 3.10), so this parser only uses
the text of the ``[package]`` or ``[project]`` table. It works on Python 3.8
and newer.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

ENDPOINT = "https://github.com/Thrainkrilleve/aa-desktop/releases/latest/download/latest.json"


def table_version(text, table):
    """The ``version = "..."`` assignment inside ``table``, for example ``[package]``."""
    in_table = False
    for raw in text.splitlines():
        line = raw.split("#", 1)[0].strip()
        if line.startswith("[") and line.endswith("]"):
            in_table = line == table
            continue
        if not in_table or "=" not in line:
            continue
        key, value = line.split("=", 1)
        if key.strip() != "version":
            continue
        value = value.strip()
        if len(value) >= 2 and value[0] == value[-1] and value[0] in "\"'":
            return value[1:-1]
        raise SystemExit("version in %s is not a quoted string" % table)
    raise SystemExit("no version in %s" % table)


def file_version(path, table):
    with open(path, encoding="utf-8") as handle:
        return table_version(handle.read(), table)


def check_desktop(root, tag):
    """Fail unless the desktop tag is ``v`` plus the shared app version."""
    root = Path(root)
    conf_path = root / "desktop/src-tauri/tauri.conf.json"
    with open(conf_path, encoding="utf-8") as handle:
        conf = json.load(handle)
    tauri = conf["version"]
    cargo = file_version(root / "desktop/src-tauri/Cargo.toml", "[package]")
    with open(root / "desktop/package.json", encoding="utf-8") as handle:
        package = json.load(handle)["version"]
    if not (tauri == cargo == package):
        raise SystemExit(
            "tauri.conf.json, Cargo.toml, and package.json versions differ "
            "(%s, %s, %s)" % (tauri, cargo, package)
        )
    expected = "v" + tauri
    if tag != expected:
        raise SystemExit(
            "tag %s does not match version %s (expected %s)" % (tag, tauri, expected)
        )
    if conf["plugins"]["updater"]["endpoints"] != [ENDPOINT]:
        raise SystemExit("updater endpoint is not this repository's latest.json")
    if conf["bundle"]["createUpdaterArtifacts"] is not True:
        raise SystemExit("createUpdaterArtifacts must be true")
    return tauri


def check_bridge(root, tag):
    """Fail unless the tag is ``bridge-v`` plus ``bridge/pyproject.toml``."""
    version = file_version(Path(root) / "bridge/pyproject.toml", "[project]")
    expected = "bridge-v" + version
    if tag != expected:
        raise SystemExit(
            "tag %s does not match bridge/pyproject.toml version %s (expected %s)"
            % (tag, version, expected)
        )
    return version


def main(argv):
    if len(argv) != 2 or argv[0] not in ("desktop-tag", "bridge-tag"):
        raise SystemExit("usage: read_version.py desktop-tag|bridge-tag TAG")
    root = Path(__file__).resolve().parent.parent
    if argv[0] == "desktop-tag":
        check_desktop(root, argv[1])
    else:
        check_bridge(root, argv[1])
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
