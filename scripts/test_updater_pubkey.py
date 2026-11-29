import base64
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

from updater_pubkey import updater_pubkey  # noqa: E402

# The public half of a test vector from tauri-plugin-updater. Not a secret.
RAW = (
    "untrusted comment: minisign public key: A49EF4746FA6E6D7\n"
    "RWTX5qZvdPSepDGWg2bz8n6ArQnBMwgQK1geVosorcbLzcunD+KJ+cYe\n"
)


def test_tauri_pub_file_is_base64_of_the_minisign_key():
    encoded = base64.b64encode(RAW.strip().encode("utf-8")).decode("ascii")
    assert encoded.startswith("dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWdu")
    # The letters RW are not a reliable check of the .pub file itself.
    decoded = base64.b64decode(encoded).decode("utf-8")
    assert "RWTX5qZvdPSepDGWg2bz8n6ArQnBMwgQK1geVosorcbLzcunD+KJ+cYe" in decoded
    assert updater_pubkey(encoded) == encoded
    assert updater_pubkey(encoded + "\n") == encoded


def test_raw_minisign_text_is_encoded_for_tauri():
    encoded = base64.b64encode(RAW.strip().encode("utf-8")).decode("ascii")
    assert updater_pubkey(RAW) == encoded
    assert updater_pubkey(RAW.strip()) == encoded


def test_rejects_empty_and_unrelated_text():
    assert updater_pubkey("") is None
    assert updater_pubkey("   ") is None
    assert updater_pubkey("REPLACE_WITH_MINISIGN_PUBLIC_KEY") is None
    assert updater_pubkey("RW") is None
    assert updater_pubkey("not-a-key") is None
    assert updater_pubkey("dW50cnVzdGVk") is None
