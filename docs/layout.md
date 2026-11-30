# Where things live

This repository holds AA Desktop: a Tauri shell, browser OIDC login, the `aa-desktop-bridge` plugin, the tier-0 launcher, and the seam that lets other Alliance Auth apps mount their own routes for the desktop client. The design is in [DESIGN.md](DESIGN.md).

## Desktop

| Path | Role |
| --- | --- |
| `desktop/src/` | Svelte 5 Command Deck shell. A server icon rail, a module rail, a route workspace, a collapsible inspector, and a bottom status bar. It calls Tauri commands and does not hold tokens or talk to Alliance Auth. Admin and Pilot Stats status open in the system browser. |
| `desktop/src-tauri/` | Window, CSP, and the capability file. Commands forward into the core. |
| `desktop/src-tauri/capabilities/main.json` | The only capability. It names shell commands. There is no `fs`, `shell`, `http`, or `opener` permission. |
| `desktop/src-tauri/tauri.conf.json` | Production CSP and the dev CSP. Neither uses `unsafe-inline` or `unsafe-eval`. |
| `desktop/core/` | Server profiles, PKCE, the loopback redirect, ID-token checks, the keychain trait, launcher URLs, and module calls. Tested without a webview. |
| `desktop/core/src/modules.rs` | Module descriptors from `GET /modules` (re-checked), module scope names, and the namespace check for module paths. |

Profiles are `servers.json` in the app config directory: display name, origin, and `moduleScopes`, the module scope names the user turned on (no tokens). `config.json` holds one flag, `allowHttpLocalhost`, default false. Refresh tokens go to the OS keychain under the service `com.example.aadesktop.refresh`, keyed by the profile id. If the keychain cannot be used, the refresh token stays in memory and the shell says so. There is no file fallback.

## Bridge

| Path | Role |
| --- | --- |
| `bridge/aa_desktop_bridge/auth.py` | Bearer-only check of django-oauth-toolkit access tokens. Unknown or expired tokens are 401. A live token missing the route scope is 403 `insufficient_scope`; a user missing the route's permissions is 403 `permission_denied`. Session cookies are ignored. |
| `bridge/aa_desktop_bridge/api.py` | Builds the API once: `GET /api/desktop/v1/discovery`, `/me`, `/modules`, then each accepted module at `modules/<id>/`. |
| `bridge/aa_desktop_bridge/modules.py` | `DesktopModule` and the checks a `desktop_module_hook` descriptor must pass before it is mounted. `required_permissions` is a floor and may be empty. A refused module is not mounted at all. See [module-contract.md](module-contract.md). |
| `bridge/aa_desktop_bridge/account.py` | `GET /me`: account, main character, linked characters, state, groups, permissions. |
| `bridge/aa_desktop_bridge/management/commands/desktop_modules.py` | Lists mounted and skipped modules and unregistered module scopes; exits 1 on any problem. |
| `bridge/aa_desktop_bridge/launcher.py` | Tier 0. Menu hooks whose `render(request)` is non-empty become links. The HTML is not returned. |
| `bridge/aa_desktop_bridge/discovery.py` | Public document: API version, public client id, OIDC paths. `signature_enforced` is false. |
| `bridge/aa_desktop_bridge/adapters.py` | Reads `desktop_module_hook` from Alliance Auth. `registered_packages()` stays empty. |
| `bridge/aa_desktop_bridge/scopes.py` | `desktop.core` is enforced. Later scope names are listed and unused. Module scopes come from each module's descriptor. |

## Module scopes and calls

- Sign-in asks for `openid profile offline_access desktop.core` plus each scope in the profile's `moduleScopes` that the server's discovery document still lists. A module the server dropped therefore cannot make sign-in fail.
- `App::enable_module` adds a module's scopes and, if the token does not hold them yet, runs the browser sign-in again for consent. If the user cancels, or the server does not grant the scopes, the module stays off and `moduleScopes` is restored. `App::disable_module` removes them; calls stop at once and the token loses the scope at the next sign-in.
- `App::module_request(server, module, method, path, query, body)` is the only way the core calls a module route.
  - The module must be listed by the server for this user and turned on locally.
  - `path` is relative to `modules/<id>/`. `..`, empty segments, percent-encoding, a query in the path, and absolute URLs are refused before anything is sent. `query` is a list the core built itself: short lowercase keys and short token values.
  - Methods are GET, POST, PUT, and DELETE.
  - The bearer token is added in Rust. A 401 refreshes once (single flight per server) and retries once.
  - Errors come back typed: 403 `insufficient_scope` is `NeedsConsent`, other 403s are `Forbidden`, 429 is `Throttled { retry_after }`, and a non-JSON body is an error.
  - Bodies are JSON or one multipart file, capped at 32 MiB.
- The shell reaches this through narrow commands. `pilotstats_call` runs one named Pilot Stats operation. It does not take a URL.

## Gamelog watcher

| Path | Role |
| --- | --- |
| `desktop/core/src/gamelog.rs` | Gamelog header, folder listing, the per-file decision, `watcher.json` and `gamelogs.json`. No network. |
| `desktop/core/src/watcher.rs` | `GamelogWatcher`: scans every 60 s (or when woken) and uploads through `App::module_request` to `pilotstats/upload`. |

- **Folder.** The default is the OS Documents folder's `EVE/logs/Gamelogs`, which follows a OneDrive redirect on Windows. On Linux, the Steam / Proton prefix for EVE (app 8500) is tried too. The user can pick another folder; the shell does that with a native dialog run from Rust. Only plain `.txt` files directly in the folder are read: no subfolders, symlinks, or odd names.
- **What is sent.**
  - The header must have the `Gamelog` title and a `Listener:` that is one of the user's characters (from `pilotstats/characters`, re-fetched every 10 minutes or after `not_owned`).
  - A log the client wrote before character select has no `Listener:` and is never sent.
  - A file is sent when it is new, grew, or shrank since the last result. Files over 25 MiB are not sent.
  - Logs last written over 7 days ago are skipped unless "include older logs" is on.
  - At most 25 uploads per scan, one at a time, each reading only the bytes that existed when the folder was listed.
- **Stops.**
  - 429: waits for `Retry-After`.
  - A missing scope: the user approves again.
  - A missing permission, sign-out, the module turned off, or a missing folder.
  - In each case the status says which, and the next scan tries again where that makes sense.
- **On disk.**
  - `watcher.json`: per server, on/off, the folder, and "include older".
  - `gamelogs.json`: per server, file name → size, character, last result, and the `parse_version` that upload was parsed with, plus the last 50 results and the server's current `parse_version`.
  - Neither holds log text or tokens; both writers refuse token-looking content. File names read back from disk are checked before they are used as paths.
- **Parser version.** `GET characters` returns `parse_version`. When that number moves up, logs still in the folder that were uploaded under an older version (or before a version was stored) are sent again, up to 25 per scan. The status bar shows the version and how many of those logs are still waiting. Re-sync runs one scan even if automatic upload is off. A missing `parse_version` on an older server leaves the old skip-if-unchanged behavior in place.

## Pilot Stats views

`desktop/core/src/pilotstats.rs` names each Pilot Stats JSON operation (leaderboard, dashboard, my stats, session, compare, events, fleets, settings, uploads, privacy, wallet opt-out, delete). The window cannot pass a URL. A 404, a missing read scope, or a missing permission comes back as a reply the view shows inline; one refused call does not blank the rest of the shell. Wallet connect, fleet-boss ESI, and Pilot Stats status open fixed site paths in the system browser. Turning read on runs the same browser consent as turning the module on, and asks for `desktop.pilotstats.read` together with `desktop.pilotstats.upload`.

## Releases and updates

| Path | Role |
| --- | --- |
| `desktop/src-tauri/src/updates.rs` | Update check on startup and every 6 h. Install only after Update & Restart. Signature checked against the current key, then the next. No updater commands for the window. |
| `.github/workflows/release.yml` | On a `v*` tag or a manual run from `main`, in the protected `release` environment: build installers, sign update files, publish `latest.json` on this repository's GitHub Releases. |
| `scripts/make_latest_json.py` | Collects the bundles under space-free names and writes `latest.json`. |
| `docs/releasing.md` | One-time minisign key, the `release` environment, and the one-click or `v*` release. |

## Seams left for later phases

- Signed `.aamod` packages: `desktop/core/src/packages.rs` (`PackageInstall`) and `registered_packages()` on the bridge. Discovery sets `signature_enforced` to false. If a server sends `true`, this client refuses the document instead of skipping the check.
- Tier 1 declarative manifests and tier 2 Python adapters: `bridge/aa_desktop_bridge/adapters.py`. The launcher only emits `kind: "link"`.
- Wormhole sidecar and notifications polling are not built yet. The core does not spawn another process.

Module webviews are not created. The shell is one window.
