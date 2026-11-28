"""Collect release files and write the updater manifest (latest.json).

The release workflow downloads each platform's bundle folder into
``<input>/<platform>/`` (``windows``, ``linux``, ``macos``) and runs:

    python scripts/make_latest_json.py --version 0.2.0 --tag v0.2.0 \\
        --repo OWNER/aa-desktop-releases --notes-file notes.txt \\
        --input bundles --output release

Files are copied to ``--output`` under space-free names (GitHub rewrites
spaces in asset names), and ``latest.json`` points the updater at them:

    {"version": "0.2.0", "notes": "...", "pub_date": "...",
     "platforms": {"windows-x86_64": {"signature": "...", "url": "..."}, ...}}

Each updater file must have its ``.sig`` next to it (made by the Tauri
bundler from the signing key). A missing signature is an error: an update
without one would be refused by every installed app anyway.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import sys
from datetime import datetime, timezone
from pathlib import Path

VERSION_RE = re.compile(r"^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$")
REPO_RE = re.compile(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$")

# (platform folder, file suffix, updater platform key or None, output name)
RULES = [
    ("windows", "-setup.exe", "windows-x86_64", "aa-desktop_{version}_windows_x64-setup.exe"),
    ("linux", ".AppImage", "linux-x86_64", "aa-desktop_{version}_linux_amd64.AppImage"),
    ("linux", ".deb", None, "aa-desktop_{version}_linux_amd64.deb"),
    ("macos", ".app.tar.gz", "darwin-aarch64", "aa-desktop_{version}_macos_aarch64.app.tar.gz"),
    ("macos", ".dmg", None, "aa-desktop_{version}_macos_aarch64.dmg"),
]


class ReleaseError(Exception):
    pass


def find_one(folder: Path, suffix: str) -> Path | None:
    matches = sorted(
        path
        for path in folder.rglob(f"*{suffix}")
        if path.is_file() and not path.name.endswith(".sig")
    )
    if len(matches) > 1:
        raise ReleaseError(f"more than one *{suffix} in {folder}: {[m.name for m in matches]}")
    return matches[0] if matches else None


def build(
    version: str,
    tag: str,
    repo: str,
    notes: str,
    input_dir: Path,
    output_dir: Path,
    now: datetime | None = None,
) -> dict:
    if not VERSION_RE.fullmatch(version):
        raise ReleaseError(f"not a version: {version!r}")
    if tag != f"v{version}":
        raise ReleaseError(f"tag {tag!r} does not match version {version!r}")
    if not REPO_RE.fullmatch(repo):
        raise ReleaseError(f"not a repository name: {repo!r}")
    output_dir.mkdir(parents=True, exist_ok=True)

    platforms: dict[str, dict] = {}
    copied: list[str] = []
    for folder_name, suffix, key, out_pattern in RULES:
        folder = input_dir / folder_name
        if not folder.is_dir():
            continue
        source = find_one(folder, suffix)
        if source is None:
            continue
        name = out_pattern.format(version=version)
        shutil.copyfile(source, output_dir / name)
        copied.append(name)
        if key is None:
            continue
        signature_file = source.with_name(source.name + ".sig")
        if not signature_file.is_file():
            raise ReleaseError(f"{source.name} has no .sig; is TAURI_SIGNING_PRIVATE_KEY set?")
        signature = signature_file.read_text(encoding="utf-8").strip()
        if not signature:
            raise ReleaseError(f"{signature_file.name} is empty")
        platforms[key] = {
            "signature": signature,
            "url": f"https://github.com/{repo}/releases/download/{tag}/{name}",
        }

    if not platforms:
        raise ReleaseError("no updater files were found")
    manifest = {
        "version": version,
        "notes": notes.strip(),
        "pub_date": (now or datetime.now(timezone.utc)).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": platforms,
    }
    (output_dir / "latest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return {"manifest": manifest, "files": copied + ["latest.json"]}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--version", required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--repo", required=True, help="OWNER/NAME of the public releases repository")
    parser.add_argument("--notes-file", type=Path)
    parser.add_argument("--input", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args(argv)
    notes = args.notes_file.read_text(encoding="utf-8") if args.notes_file else ""
    try:
        result = build(args.version, args.tag, args.repo, notes, args.input, args.output)
    except ReleaseError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    for name in result["files"]:
        print(name)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
