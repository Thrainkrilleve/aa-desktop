# AA Desktop

A desktop client for [Alliance Auth](https://gitlab.com/allianceauth/allianceauth), with Alliance Auth as the source of truth. This repository is **phase 1**:

- A Tauri 2 and Svelte shell where you add, select, and remove Alliance Auth servers.
- Sign-in with OIDC Authorization Code and PKCE in the **system browser**. The redirect is a loopback listener on `127.0.0.1` and a random port.
- The refresh token is stored in the OS keychain (Windows Credential Manager, macOS Keychain, Linux Secret Service). If the keychain cannot be used, the app stays signed in until you quit and says so. It does not write tokens to a file.
- `aa-desktop-bridge`, a Django app under `bridge/`. It checks django-oauth-toolkit bearer tokens and a scope on each route, and it serves `/api/desktop/v1/discovery`, `/me`, and `/modules`.
- Tier 0 launcher: the bridge lists Alliance Auth menu items the signed-in user can see, and the app opens each one in the system browser.
- Module routes: another Alliance Auth app can mount its own API under `/api/desktop/v1/modules/<id>/` through `desktop_module_hook`, behind its own scope and its Alliance Auth permissions. See [bridge/README.md](bridge/README.md).

Signed `.aamod` packages, tier 1 and tier 2 adapters, and the wormhole module are later phases. The places they will plug in are listed in [docs/layout.md](docs/layout.md). The design is [docs/DESIGN.md](docs/DESIGN.md).

Every example host in this repository is `example.com`. Do not commit real hostnames, addresses, client ids, or keys.

## Development setup

You need Rust stable (1.90 or newer; Tauri 2.12 asks for 1.90), Node.js 22, and Python 3.10 or newer. On Linux the keychain crate links libdbus, and the shell links WebKitGTK:

```bash
sudo apt-get install libdbus-1-dev pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```

Bridge tests (Django and django-oauth-toolkit, no Alliance Auth install):

```bash
python -m venv .venv
source .venv/bin/activate
pip install -e "./bridge[dev]"
pytest bridge
```

Desktop core tests, then the shell UI:

```bash
cd desktop
npm ci --ignore-scripts
npm run build
cargo test -p aa-desktop-core
cargo build -p aa-desktop
```

`npm run tauri dev` starts the Vite server on `127.0.0.1:1420` and the window. The dev CSP allows that origin and still does not allow `unsafe-inline`.

## Try it against a local Alliance Auth 5.5

These steps assume a local Alliance Auth 5.5 with `allianceauth-oidc-provider` mounted at `/o/`, and that django-oauth-toolkit allows the `http` scheme for loopback redirects (DOT accepts any port on `127.0.0.1` and `[::1]` when the registered URI has no port).

1. Install the bridge into that environment and add it to the settings:

   ```python
   INSTALLED_APPS += ["aa_desktop_bridge"]
   ```

   ```python
   # project urls
   path("", include("aa_desktop_bridge.urls")),
   ```

2. Register the scopes. Merge these into the existing `OAUTH2_PROVIDER["SCOPES"]` map; do not replace scopes the provider already uses. The app signs in with `openid profile offline_access desktop.core`, so `offline_access` must be registered too if your provider does not list it yet; otherwise the browser sign-in fails with an invalid scope:

   ```python
   "offline_access": "Stay signed in to AA Desktop",
   "desktop.core": "See your Alliance Auth account and open apps you can already access.",
   ```

   Each module adds its own scope (for example Pilot Stats' `desktop.pilotstats.upload`); `python manage.py desktop_modules` lists any that are missing.

3. Create one **public** OAuth application in the Alliance Auth admin (django-oauth-toolkit):

   - Client type: public
   - Grant: authorization code
   - Redirect URIs: `http://127.0.0.1/callback` and `http://[::1]/callback` (no port)
   - Algorithm: RS256, the same key the provider already uses for ID tokens
   - Skip authorization: off
   - Refresh tokens: on

   Put that application's client id in settings. It is a public client id, but keep the real value out of this repository:

   ```python
   AA_DESKTOP_OIDC_CLIENT_ID = "the-public-client-id"
   ```

4. Confirm `GET /api/desktop/v1/discovery` on the Alliance Auth origin returns `client_id`, `signature_enforced: false`, and paths that start with `/`. It must not echo the request host.

5. Build and run the shell (`npm run tauri dev` from `desktop/`). For `http://127.0.0.1`, `http://localhost`, or an `http://<name>.localhost` host that resolves only to this computer, turn on **Development servers** in a debug build, or set `allowHttpLocalhost` to `true` in the app's `config.json` and restart. A release build will not turn that flag on from the UI. `https://` servers do not need it.

6. Add the server by its origin (`http://127.0.0.1:8000` or `https://auth.example.com`). The app fetches discovery and, for https, requires a certificate the system trust store accepts. There is no control to ignore a bad certificate.

7. Sign in. The system browser opens the Alliance Auth authorize URL. After you sign in (including whatever 2FA the site uses), the browser hits `http://127.0.0.1:<random>/callback` and you can close the tab. The shell should show your username and main character from `/me`, then the menu items from `/modules`. Open one. It should be a page on the same origin, in the system browser.

8. Quit and start the app again. If the OS keychain stored the refresh token, it signs in again without the browser. If you are on a machine with no Secret Service (or the collection is locked and cannot be opened), the shell says the session is memory-only and asks you to sign in again after a restart.

Sign-out deletes the keychain item and tries `POST /o/revoke_token/`. If the server is down, the local token is still deleted.

## Security choices that are intentional

- No plaintext token file, database, environment variable, or log line. Diagnostics are built without token fields and passed through a redaction helper.
- The bridge does not accept a session cookie, a token in the query string, or a token that lacks `desktop.core`.
- Discovery paths are joined onto the origin you confirmed. Redirects off that origin are refused. A discovery document with `signature_enforced: true` is refused, because this version does not verify the publisher key yet.
- The webview has no filesystem scope and no `fs`, `shell`, `http`, or `opener` plugin. Opening the browser is a Rust command.
