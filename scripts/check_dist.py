"""Fail if the production shell bundle contains inline scripts or styles."""

import re
import sys
from pathlib import Path

html = Path(sys.argv[1]).read_text(encoding="utf-8")
if "unsafe-inline" in html or "unsafe-eval" in html:
    sys.exit("dist HTML mentions an unsafe CSP keyword")
if "<style" in html.lower():
    sys.exit("dist HTML contains a style element")
for match in re.finditer(r"<script\b([^>]*)>", html, re.IGNORECASE):
    if "src=" not in match.group(1):
        sys.exit("dist HTML contains an inline script")
print("dist HTML keeps scripts and styles in files")
