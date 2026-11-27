"""Seams for later phases.

Tier 0 (this phase) is the launcher: menu hooks become links opened in the
system browser. Nothing in this module loads a manifest or imports another
AA app.

* ``desktop_module_hook`` is the registry name a later adapter will use.
* ``registered_packages`` stays empty until signed ``.aamod`` packages exist.
* Tier 1 (declarative manifests) and tier 2 (Python adapters) plug in here
  and stay fail-closed: an adapter that cannot prove its version range
  disables itself instead of exposing models.
"""

from __future__ import annotations

DESKTOP_MODULE_HOOK = "desktop_module_hook"


def registered_packages() -> list[dict]:
    """Signed package descriptors advertised to the desktop client.

    Always empty in this phase. A later phase returns descriptors whose
    bytes were signature-checked before they were stored.
    """

    return []


def registered_module_hooks() -> list:
    """Hook callables registered under ``desktop_module_hook``.

    Importing Alliance Auth is deferred so the bridge still imports in a
    test settings module that does not install it. Failures yield an empty
    list (nothing extra is exposed).
    """

    try:
        from allianceauth.hooks import get_hooks
    except ImportError:
        return []
    try:
        return list(get_hooks(DESKTOP_MODULE_HOOK))
    except Exception:
        return []
