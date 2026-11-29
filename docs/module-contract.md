# Bridge module contract

An Alliance Auth app registers a desktop module with `desktop_module_hook`. The hook returns a `DesktopModule`. The bridge mounts the router at `/api/desktop/v1/modules/<id>/` only when the descriptor passes the checks in `bridge/aa_desktop_bridge/modules.py`. A refused module is not mounted at all.

Authentication stays bearer-only. A session cookie is not a credential. A route still needs the scopes it names, and `desktop.core` does not satisfy a module scope. Origin checks, PKCE, and the keychain rules are unchanged.

## Permission floor

`required_permissions` is the floor for the whole module.

- **Empty tuple.** Any active signed-in user is offered the module in `GET /api/desktop/v1/modules` and `GET /me` (`modules_available`). Routes that do not add permissions of their own are readable by that user. This is the shape for a native read view such as a leaderboard or a personal stats page.
- **One or more permissions.** The user must hold every one of them or the module is not listed. Every route must require at least that set.

A route may require **more** than the floor. Those extra Alliance Auth permissions apply only to that route. Upload and admin routes use this. A user who can see the module and who holds the route's scope still receives `403 permission_denied` when they lack an extra permission.

```python
SCOPE_READ = "desktop.board.read"
SCOPE_WRITE = "desktop.board.write"
router = Router()

@router.get("leaderboard", auth=DesktopBearer([SCOPE_READ]))
def leaderboard(request):
    ...

@router.post(
    "upload",
    auth=DesktopBearer([SCOPE_WRITE], permissions=("board.basic_access",)),
)
def upload(request):
    ...

@hooks.register("desktop_module_hook")
def register_desktop_module():
    return DesktopModule(
        id="board",
        name="Board",
        version="1.0.0",
        scopes={
            SCOPE_READ: "See the board.",
            SCOPE_WRITE: "Upload to the board.",
        },
        required_permissions=(),
        router=router,
    )
```

`board.basic_access` in that sketch is the app's own permission. The bridge does not invent it. The same pattern is `pilotstats.basic_access` for upload and `pilotstats.view_status` for a status route, with the read routes left on the empty floor.

Other rules, unchanged:

- `id` matches `[a-z][a-z0-9-]{1,31}` and is not reserved (`bridge`, `core`, `desktop`, `generic`).
- Scopes are `desktop.<id>` or `desktop.<id>.<name>` only.
- Every route uses `DesktopBearer` alone. A second, weaker authenticator is refused.
- The router is flat. Paths must not start with `package` or `openapi.json`.

`manage.py desktop_modules` prints `requires any signed-in user` for an empty floor.

## `GET /api/desktop/v1/me`

Bearer token, scope `desktop.core`. The body is:

| Field | Meaning |
| --- | --- |
| `user_id`, `username` | The Django user. |
| `main_character` | The profile's main character, or `null`. `character_id`, `character_name`, `corporation_name`, `alliance_name`. |
| `characters` | Linked characters. Empty when Alliance Auth's ownership relation is not present. |
| `state` | Auth state name, or `null`. |
| `groups`, `permissions` | Group names and permission names the user holds. |
| `scopes` | Scopes on this access token. |
| `modules_available` | Module ids whose floor this user meets. |

Each item in `characters`:

| Field | Meaning |
| --- | --- |
| `character_id`, `character_name` | The EVE character. |
| `corporation_id`, `corporation_name`, `corporation_ticker` | Corporation, any of them `null` when unknown. |
| `alliance_id`, `alliance_name`, `alliance_ticker` | Alliance, any of them `null` when the character has none. |
| `is_main` | True for the profile's main character. |

The main character is listed first, then the others by name. Ownership hashes and other credential-like fields are not included. Email is not included.
