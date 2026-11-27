# aa-desktop-bridge

Alliance Auth plugin for [AA Desktop](../README.md). It mounts a django-ninja API at `/api/desktop/v1/`.

Phase 1 routes:

| Method | Path | Auth |
| --- | --- | --- |
| `GET` | `/api/desktop/v1/discovery` | none |
| `GET` | `/api/desktop/v1/me` | Bearer access token, scope `desktop.core` |
| `GET` | `/api/desktop/v1/modules` | Bearer access token, scope `desktop.core` |

Session cookies are not a credential. See the repository README for installing it on Alliance Auth 5.5 and for the OIDC client the desktop app expects.
