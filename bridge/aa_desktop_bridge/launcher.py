"""Tier-0 launcher.

Lists Alliance Auth menu hooks the current user can see, using the same
signal the side menu uses: ``render(request)`` returns empty when the app
hides the item. The response is structured data, never the rendered HTML.
"""

from __future__ import annotations

import logging
import re
from collections.abc import Iterable, Sequence
from dataclasses import dataclass

from django.http import HttpRequest
from django.urls import NoReverseMatch, reverse

logger = logging.getLogger(__name__)

_ID_RE = re.compile(r"^[A-Za-z0-9_.:-]{1,128}$")
_LABEL_MAX = 150


@dataclass(frozen=True)
class LauncherLink:
    id: str
    kind: str
    label: str
    url_name: str
    path: str
    order: int
    count: int | None


def visible_links(request: HttpRequest, hooks: Sequence[object] | None = None) -> list[LauncherLink]:
    """Return launcher links for ``request.user``.

    ``hooks`` overrides the Alliance Auth registry. Tests pass fakes.
    Production loads ``menu_item_hook``. A hook that throws, renders an
    empty string, or has a URL name that does not reverse to a single-slash
    path is omitted.
    """

    items = list(hooks) if hooks is not None else _load_menu_hooks()
    links: list[LauncherLink] = []
    for item in items:
        link = _link_from_item(request, item)
        if link is not None:
            links.append(link)
    links.sort(key=lambda link: (link.order, link.label.lower(), link.id))
    return links


def _load_menu_hooks() -> list[object]:
    try:
        from allianceauth.hooks import get_hooks
    except ImportError:
        logger.info("allianceauth is not installed; launcher list is empty")
        return []
    try:
        producers = get_hooks("menu_item_hook")
    except Exception:
        logger.warning("menu_item_hook registry failed; launcher list is empty")
        return []

    items: list[object] = []
    for produce in producers:
        try:
            produced = produce()
        except Exception:
            logger.warning("a menu hook failed to construct; omitting it")
            continue
        if isinstance(produced, (list, tuple)):
            items.extend(produced)
        elif produced is not None:
            items.append(produced)
    return items


def _link_from_item(request: HttpRequest, item: object) -> LauncherLink | None:
    render = getattr(item, "render", None)
    url_name = getattr(item, "url_name", None)
    if not callable(render) or not isinstance(url_name, str):
        return None
    if not _ID_RE.fullmatch(url_name):
        return None

    try:
        rendered = render(request)
    except Exception:
        logger.warning("menu hook %s failed while rendering; omitting it", url_name)
        return None
    if not isinstance(rendered, str) or not rendered.strip():
        return None

    path = _safe_path(url_name)
    if path is None:
        return None

    label = _label(getattr(item, "text", url_name))
    order = _order(getattr(item, "order", None))
    count = _count(getattr(item, "count", None))
    return LauncherLink(
        id=url_name,
        kind="link",
        label=label,
        url_name=url_name,
        path=path,
        order=order,
        count=count,
    )


def _safe_path(url_name: str) -> str | None:
    try:
        path = reverse(url_name)
    except NoReverseMatch:
        return None
    except Exception:
        return None
    if not isinstance(path, str):
        return None
    if not path.startswith("/") or path.startswith("//"):
        return None
    if "\\" in path or "://" in path or "\x00" in path:
        return None
    return path


def _label(value: object) -> str:
    text = str(value).replace("\r", " ").replace("\n", " ").strip()
    if not text or "<" in text or ">" in text:
        return "App"
    if len(text) > _LABEL_MAX:
        return text[:_LABEL_MAX]
    return text


def _order(value: object) -> int:
    if isinstance(value, bool) or not isinstance(value, int):
        return 9999
    return value


def _count(value: object) -> int | None:
    if isinstance(value, bool) or not isinstance(value, int):
        return None
    if value < 0:
        return None
    return value


def links_as_dicts(links: Iterable[LauncherLink]) -> list[dict]:
    return [
        {
            "id": link.id,
            "kind": link.kind,
            "label": link.label,
            "url_name": link.url_name,
            "path": link.path,
            "order": link.order,
            "count": link.count,
        }
        for link in links
    ]
