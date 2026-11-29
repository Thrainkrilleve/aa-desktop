"""Recognize a Tauri updater public key.

``tauri signer generate`` writes a ``.pub`` file that is the base64 encoding
of a minisign public key. Decoded, it looks like::

    untrusted comment: minisign public key: …
    RW…

``plugins.updater.pubkey`` is that base64 string, not the ``RW`` line itself.
A raw minisign key (text that already contains the ``RW`` line) is accepted
too. Python 3.8 and newer. The key is read from the environment, not argv.
"""

from __future__ import annotations

import base64
import binascii
import os
import re
import sys

_KEY_LINE = re.compile(r"^RW[A-Za-z0-9+/]{40,}={0,2}$")
_BASE64 = re.compile(r"^[A-Za-z0-9+/]+={0,2}$")


def _key_lines(text):
    return [line.strip() for line in text.splitlines() if _KEY_LINE.match(line.strip())]


def updater_pubkey(raw):
    """Return the base64 string Tauri expects, or None.

    The return value is what ``plugins.updater.pubkey`` should hold.
    """
    raw = (raw or "").strip()
    if not raw or "REPLACE" in raw or len(raw) > 8192:
        return None
    compact = "".join(raw.split())
    if _BASE64.match(compact):
        try:
            decoded = base64.b64decode(compact)
            text = decoded.decode("utf-8")
        except (binascii.Error, ValueError, UnicodeDecodeError):
            text = ""
        if "untrusted comment" in text and _key_lines(text):
            return compact
    if _key_lines(raw):
        return base64.b64encode(raw.encode("utf-8")).decode("ascii")
    return None


def main():
    if updater_pubkey(os.environ.get("PUBKEY", "")) is None:
        sys.stderr.write(
            "::error::Set AA_DESKTOP_UPDATER_PUBKEY to the .pub file from "
            "`tauri signer generate` (a base64 minisign public key).\n"
        )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
