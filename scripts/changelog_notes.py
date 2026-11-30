"""Pull one version's notes out of a Keep a Changelog file.

Python 3.8 and newer. A missing section returns None so the caller can use
the annotated tag message instead.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

_HEADING = re.compile(r"^## \[([^\]]+)\]")


def changelog_section(text, version):
    """Body under ``## [version]``, without the heading. None if absent."""
    lines = text.splitlines()
    start = None
    for index, line in enumerate(lines):
        match = _HEADING.match(line)
        if match and match.group(1) == version:
            start = index + 1
            break
    if start is None:
        return None
    end = len(lines)
    for index in range(start, len(lines)):
        if lines[index].startswith("## "):
            end = index
            break
    body = "\n".join(lines[start:end]).strip()
    return body or None


def notes_for_release(changelog, version, fallback):
    found = changelog_section(changelog, version)
    if found:
        return found
    fallback = (fallback or "").strip()
    if fallback:
        return fallback
    return "AA Desktop " + version


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--version", required=True)
    parser.add_argument("--changelog", type=Path, required=True)
    parser.add_argument("--fallback", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args(argv)
    changelog = args.changelog.read_text(encoding="utf-8") if args.changelog.is_file() else ""
    fallback = args.fallback.read_text(encoding="utf-8") if args.fallback.is_file() else ""
    notes = notes_for_release(changelog, args.version, fallback)
    args.output.write_text(notes + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
