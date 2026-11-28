import json
import sys
from datetime import datetime, timezone
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).parent))

from make_latest_json import ReleaseError, build  # noqa: E402

NOW = datetime(2026, 11, 28, 12, 0, tzinfo=timezone.utc)
REPO = "example/aa-desktop-releases"


def bundle(root: Path, folder: str, name: str, signed: bool = True) -> None:
    path = root / folder / "nested" / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"binary")
    if signed:
        path.with_name(name + ".sig").write_text("c2lnbmF0dXJl\n", encoding="utf-8")


def test_manifest_and_renamed_files(tmp_path):
    bundles = tmp_path / "bundles"
    bundle(bundles, "windows", "AA Desktop_0.2.0_x64-setup.exe")
    bundle(bundles, "linux", "AA Desktop_0.2.0_amd64.AppImage")
    bundle(bundles, "linux", "AA Desktop_0.2.0_amd64.deb", signed=False)
    out = tmp_path / "release"
    result = build("0.2.0", "v0.2.0", REPO, "First release.\n", bundles, out, now=NOW)

    manifest = json.loads((out / "latest.json").read_text(encoding="utf-8"))
    assert manifest == result["manifest"]
    assert manifest["version"] == "0.2.0"
    assert manifest["notes"] == "First release."
    assert manifest["pub_date"] == "2026-11-28T12:00:00Z"
    assert set(manifest["platforms"]) == {"windows-x86_64", "linux-x86_64"}
    windows = manifest["platforms"]["windows-x86_64"]
    assert windows["signature"] == "c2lnbmF0dXJl"
    assert windows["url"] == (
        f"https://github.com/{REPO}/releases/download/v0.2.0/aa-desktop_0.2.0_windows_x64-setup.exe"
    )
    for name in result["files"]:
        assert " " not in name
        assert (out / name).is_file()
    assert "aa-desktop_0.2.0_linux_amd64.deb" in result["files"]


def test_an_unsigned_updater_file_is_an_error(tmp_path):
    bundles = tmp_path / "bundles"
    bundle(bundles, "windows", "AA Desktop_0.2.0_x64-setup.exe", signed=False)
    with pytest.raises(ReleaseError, match="no .sig"):
        build("0.2.0", "v0.2.0", REPO, "", bundles, tmp_path / "out", now=NOW)


@pytest.mark.parametrize(
    "version, tag, repo",
    [
        ("0.2.0", "v0.2.1", REPO),
        ("0.2", "v0.2", REPO),
        ("0.2.0", "v0.2.0", "not a repo"),
        ("0.2.0", "v0.2.0", "a/b/c"),
    ],
)
def test_bad_inputs_are_refused(tmp_path, version, tag, repo):
    with pytest.raises(ReleaseError):
        build(version, tag, repo, "", tmp_path, tmp_path / "out", now=NOW)


def test_nothing_to_release_is_an_error(tmp_path):
    (tmp_path / "bundles" / "windows").mkdir(parents=True)
    with pytest.raises(ReleaseError, match="no updater files"):
        build("0.2.0", "v0.2.0", REPO, "", tmp_path / "bundles", tmp_path / "out", now=NOW)


def test_two_candidates_are_an_error(tmp_path):
    bundles = tmp_path / "bundles"
    bundle(bundles, "windows", "AA Desktop_0.2.0_x64-setup.exe")
    bundle(bundles, "windows", "Other_0.2.0_x64-setup.exe")
    with pytest.raises(ReleaseError, match="more than one"):
        build("0.2.0", "v0.2.0", REPO, "", bundles, tmp_path / "out", now=NOW)
