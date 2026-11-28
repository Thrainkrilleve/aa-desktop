# Where things live

This repository holds AA Desktop: a Tauri shell, browser OIDC login, the `aa-desktop-bridge` plugin, the tier-0 launcher, and the seam that lets other Alliance Auth apps mount their own routes for the desktop client. The design is in [DESIGN.md](DESIGN.md).

## Desktop

| Path | Role |
| --- | --- |
| `desktop/src/` | Svelte 5 shell. It calls Tauri commands and does not hold tokens or talk to Alliance Auth. |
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
| `bridge/aa_desktop_bridge/modules.py` | `DesktopModule` and the checks a `desktop_module_hook` descriptor must pass before it is mounted. A refused module is not mounted at all. |
| `bridge/aa_desktop_bridge/management/commands/desktop_modules.py` | Lists mounted and skipped modules and unregistered module scopes; exits 1 on any problem. |
| `bridge/aa_desktop_bridge/launcher.py` | Tier 0. Menu hooks whose `render(request)` is non-empty become links. The HTML is not returned. |
| `bridge/aa_desktop_bridge/discovery.py` | Public document: API version, public client id, OIDC paths. `signature_enforced` is false. |
| `bridge/aa_desktop_bridge/adapters.py` | Reads `desktop_module_hook` from Alliance Auth. `registered_packages()` stays empty. |
| `bridge/aa_desktop_bridge/scopes.py` | `desktop.core` is enforced. Later scope names are listed and unused. Module scopes come from each module's descriptor. |

## Module scopes and calls

- Sign-in asks for `openid profile offline_access desktop.core` plus each scope in the profile's `moduleScopes` that the server's discovery document still lists. A module the server dropped therefore cannot make sign-in fail.
- `App::enable_module` adds a module's scopes and, if the token does not hold them yet, runs the browser sign-in again for consent. If the user cancels, or the server does not grant the scopes, the module stays off and `moduleScopes` is restored. `App::disable_module` removes them; calls stop at once and the token loses the scope at the next sign-in.
- `App::module_request(server, module, method, path, body)` is the only way the core calls a module route.
  - The module must be listed by the server for this user and turned on locally.
  - `path` is relative to `modules/<id>/`. `..`, empty segments, percent-encoding, queries and absolute URLs are refused before anything is sent.
  - The bearer token is added in Rust. A 401 refreshes once (single flight per server) and retries once.
  - Errors come back typed: 403 `insufficient_scope` is `NeedsConsent`, other 403s are `Forbidden`, 429 is `Throttled { retry_after }`, and a non-JSON body is an error.
  - Bodies are JSON or one multipart file, capped at 32 MiB.
- None of this is a webview command yet. The shell gets narrow commands for it with the Pilot Stats panel.

## Seams left for later phases

- Signed `.aamod` packages: `desktop/core/src/packages.rs` (`PackageInstall`) and `registered_packages()` on the bridge. Discovery sets `signature_enforced` to false. If a server sends `true`, this client refuses the document instead of skipping the check.
- Tier 1 declarative manifests and tier 2 Python adapters: `bridge/aa_desktop_bridge/adapters.py`. The launcher only emits `kind: "link"`.
- Wormhole sidecar, notifications polling, and the updater are not in this phase. The core does not spawn another process.

Module webviews are not created. The shell is one window.
