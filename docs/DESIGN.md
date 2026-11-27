# AA Desktop: an all-in-one EVE alliance app with Alliance Auth as the base

Status: **design only**. No code, no repos, nothing pushed. Written Thursday Nov 26, 2026 (America/Denver).
Owner direction (Austin): one desktop app, Alliance Auth (AA) as the base, with wormies/WormholeSystems, buyback, timers and the rest as modules. A later addition asks for an installable-module system like AA's app model (section 7).

Placeholders: `auth.example.com` is an AA instance, `map.example.com` is a WormholeSystems (Rust) instance. Real hostnames, client IDs, keys and fingerprints never go in this file or any repo.

Working name: **AA Desktop** (placeholder).

---

## 0. Summary and the decisions that shape everything

1. **The upstream desktop app is not Tauri and has no webview.** I checked `desktop/` in the beta checkout (`0.1.0-alpha.10`): it is a native Rust app on **GPUI** (`gpui-kit`), packaged by **cargo-packager**, updated by `cargo-packager-updater` with a compiled-in minisign-style public key. It uses `global-hotkey`, `arboard` (clipboard), `tray-icon`, an overlay window (Windows/macOS pop-up, Wayland layer-shell), EVE chat-log tailing for "where am I", and a **personal access token stored in plaintext TOML** (0600 on Unix, nothing on Windows beyond the user profile ACL). Code is unsigned. About 11k lines, MIT.
   Consequence: it cannot be "embedded" in a web-based host, and a GPUI shell gives no webview isolation for third-party modules.
2. **Recommended host: Tauri 2 (Rust core, Svelte/TypeScript UI).** Modules are sandboxed web bundles, each in its **own webview** with its own origin, strict CSP and zero direct privileges. A small, fixed set of **first-party native capabilities** (hotkeys, chat-log, clipboard, overlay) lives in Rust in the core. Austin keeps Rust and Svelte, avoids PHP, and matches the upstream website's frontend language.
3. **The wormhole module starts as a supervised upstream sidecar, not a rewrite.** Phase 1 runs the stock upstream desktop binary as a child process, with a short-lived map-server token handed over by the core (this needs one small, upstream-friendly patch to read the token from an env var or stdin instead of the TOML file). Later phases port the headless parts (`scan.rs`, `jump.rs`, `chatlog.rs`, `hotkeys.rs`) into a shared crate and rebuild the UI in Svelte. Details in 4.1.

Everything on the AA side goes through **one new AA plugin** (working name `aa-desktop-bridge`, section 5) that exposes a small, versioned REST API (django-ninja) authorised by OIDC access tokens with per-module scopes. AA itself has no general REST API (its documented developer API is Python-internal helpers such as notifications, Discord service and django-esi), so this plugin is the missing piece and the largest server-side cost.

4. **Apps with no desktop module get a layered porting layer (section 5A), not a promise to talk to every app's developers.** Tier 0: every installed app with a menu hook appears in the app and opens in the browser. Tier 1: read-only, permission-checked, **declarative** adapters (YAML manifests, row scope required, secrets denylisted, admin-approved) rendered by one first-party generic viewer, with introspection used as a report/validation tool, not as live auto-exposure. Tier 2: small reviewed Python adapters, the only place writes exist. Rendered-page fallback is optional and late; embedding the AA site in a webview is rejected.

Rough total: **core + login + 3 first-party modules ≈ 10–14 weeks of focused work**, then the module platform, the adapter layer (about 7–10 weeks, overlapping), and the wormhole port. Phased in section 9.

---

## 1. Goals, non-goals, constraints

Goals
- One install, many AA instances (alliances, test vs live), one login per instance.
- Login through AA only, in the **system browser**, so whatever AA enforces (2FA, WebAuthn/YubiKey, SSO policies) is what the app inherits.
- Modules: wormhole map, buyback, fleet/AFAT, timers, groups/services, notifications, plus third-party modules later.
- Windows and Linux first-class, macOS nice-to-have (builds in CI, ad-hoc or Developer ID signed, no promises).
- Secure by default; no convenience fallbacks (section 8).

Non-goals (v1)
- No replacement for the AA web UI. Admin work stays in AA.
- No third-party **native** code. Only first-party Rust. Third-party modules are web bundles only.
- No mobile.
- No offline-first sync engine. Caching only.

Constraints
- AA 5.5.0, `allianceauth-oidc-provider` already on (provider at `/o/`, 60 s access tokens, refresh rotation, two local patches in the live/COMP builds).
- Provider is django-oauth-toolkit (DOT). Relevant verified behaviour (from DOT docs): PKCE required by default; exact redirect matching except **loopback IP literals `127.0.0.1` / `[::1]` accept any port** when registered without a port; `http` must stay in `ALLOWED_REDIRECT_URI_SCHEMES` for that; private-use schemes can be added; custom scopes via `SCOPES`/scopes backend; device-authorization grant merged upstream in Nov 2025 (whether the DOT version pinned by AA 5.5.0 has it is unchecked).
- Rust map server (WormholeSystems beta) will accept AA as the sole login via the provider patch in `MIGRATION-PLAN.md` §2a. Its API is Bearer PAT (`wst_...`).

---

## 2. Server picker and login

### 2.1 Server list
- A **server profile** = `{ id (local UUID), display_name, aa_base_url (https), discovered metadata, pinned trust anchors, created_at }`. Metadata is fetched from `https://auth.example.com/api/desktop/v1/discovery` (unauthenticated, cacheable, signed; see 2.4).
- Add server: paste URL or open a `aadesktop://add-server?url=...&fp=...` invite link (admin-generated; `fp` is the publisher-key fingerprint, 7.4). The app shows the host, the TLS certificate status, and the fingerprint, and the user confirms.
- Rules: **https only** (the single exception, `http://localhost`/`127.0.0.1`, is behind a visible "development server" switch that is off by default and not available in release builds' UI unless enabled in a config file the user edits). No redirect-following to another origin during discovery. Hostname is shown in punycode and Unicode, with a warning on mixed scripts.
- Several servers can be signed in at once. Each has its own keychain item, module set, cache and notification stream. One "active" server in the main window, background polling for the rest (configurable).
- The map server (`map.example.com`) is **not** a separate login: it is a service advertised by the AA server's discovery document (`services.wormholesystems.base_url`), and its authorisation comes from the AA login (4.1).

### 2.2 Login: OIDC authorization code + PKCE in the system browser
1. Core generates `state`, `nonce`, and a PKCE `code_verifier` (32 random bytes, `S256`).
2. Core opens a **loopback listener** on `127.0.0.1` with an OS-assigned port, bound to loopback only, one request, 120 s timeout, then closes.
3. Core opens the AA authorize URL in the **default system browser** (never an embedded webview: WebAuthn/YubiKey and password managers behave properly in the real browser, and the app never sees the password).
   `redirect_uri = http://127.0.0.1:<port>/callback`, `scope = openid profile offline_access desktop.core ...`, `code_challenge_method=S256`, `prompt=select_account` if multiple AA accounts matter.
4. Callback validates `state` (constant-time), rejects anything but `GET /callback`, ignores the `Host` header if it is not `127.0.0.1:<port>`, and answers with a static "you can close this tab" page (no reflected content).
5. Token exchange over TLS with the verifier. Validate ID token: signature against the server's JWKS (cached, refreshed on `kid` miss), `iss`, `aud`, `exp`, `nonce`. Pin `iss` to the server profile.
6. Store tokens (2.3). Fetch `/api/desktop/v1/me` to build the session view (groups, state, permissions, modules).

Fallbacks, in order, only when the loopback flow is impossible (locked-down host or firewall):
- **Device authorization grant** (RFC 8628) if the AA's DOT supports it. The user enters a short code in any browser. **Verify** on the live version; if absent, a DOT upgrade is a prerequisite, not something the app works around.
- A private-use scheme (`com.example.aadesktop:/callback`) registered in DOT. Less safe than loopback on desktop (another app can claim the scheme), so it is last.
- No "paste a long-lived token" mode and no username/password in the app. That is deliberate (section 8).

AA-side prerequisite: one **public** OAuth application, `redirect_uris = http://127.0.0.1/callback http://[::1]/callback`, PKCE required, `S256` only (set DOT's RFC 9700 PKCE compliance flag), refresh tokens on, and the module scopes registered (section 5.3). A separate client per AA instance. The server admin creates it once; the app learns its `client_id` from discovery. Existing wormies/Rust-test confidential clients are untouched.

### 2.3 Token storage: OS keychain only
- Windows: Credential Manager (backed by DPAPI). Linux: Secret Service via libsecret (GNOME Keyring, KWallet's Secret Service). macOS: Keychain. Use one vetted abstraction (the `keyring` crate class of library) behind a small trait so it can be audited.
- What is stored: the **refresh token** (and the access token only in memory). One item per `(server profile)`. Label includes the profile id only, no username.
- **No plaintext fallback.** If no keychain is available (headless Linux, locked collection that cannot be unlocked), the app runs **session-only**: tokens in memory, re-login on every start, and it says so. It never writes tokens to TOML/SQLite/env/logs. This is a direct lesson from the upstream app (plaintext PAT) and from the rocketencrypt review (plaintext private key).
- Refresh handling: single-flight refresh in the core (one in-flight request per server), write the new refresh token to the keychain **before** discarding the old one, tolerate DOT's refresh-rotation grace window. If refresh fails with `invalid_grant`, drop the item and require login. The refresh token is never exposed to any webview.
- Honest limit: DPAPI and Secret Service protect against other OS users and offline disk theft, **not** against malware running as Austin in his session. Mitigations: 60 s access tokens, refresh rotation, a "revoke this device" entry on AA (DOT application grants), a per-device label in the token request, and optional app lock (8.3).

### 2.4 Discovery document (server-signed metadata)
`GET /api/desktop/v1/discovery` returns: API version range, `client_id`, scopes catalogue, `services` (map server base URL etc.), the module list (section 7.5), the AA plugin versions it can vouch for, and an Ed25519 detached signature by the **server publisher key** (7.4). The app refuses discovery whose signature does not verify against the pinned key. This stops a hijacked DNS/CDN from feeding the app a different module set. TLS is still required.

---

## 3. Application architecture

```
+-----------------------------------------------------------------------+
| Core process (Rust, Tauri 2)                                          |
|  server registry | auth (OIDC) | keychain | token broker              |
|  API client (per-server, reqwest + rustls, timeouts, size limits)     |
|  module manager (verify, install, update, uninstall, permissions)     |
|  IPC broker (capability checks, rate limits, audit log)               |
|  notifications hub | scheduler | updater | tray                       |
|  first-party native capabilities: hotkeys, clipboard, chatlog, overlay|
+----------+---------------------+---------------------+----------------+
           | brokered IPC        | brokered IPC        | stdio/IPC
   +-------v------+      +-------v------+      +-------v----------+
   | Shell webview|      | Module       |      | Sidecar (1st     |
   | (first-party |      | webview(s)   |      | party only):     |
   | UI, own CSP) |      | one per      |      | upstream wormhole|
   +--------------+      | module/inst. |      | helper (phase 1) |
                         +--------------+      +------------------+
```

Principles
- **The core is the only thing that holds secrets or talks to the network.** Webviews get no tokens and no direct network (CSP `connect-src 'none'`). A module asks the core to call `GET /modules/buyback/orders`, and the core attaches the token, enforces the namespace, scopes and size limits.
- **Identity of a caller comes from the Rust side** (the webview label the core assigned), never from a field the page sends. A module cannot claim to be another module.
- Native capabilities are a **closed list owned by the core** and versioned with the app. Modules request them in the manifest; the user approves.
- UI language: Svelte + TypeScript. State per module is isolated; the shell has no access to module internals.

### 3.1 Shell UI
Server switcher, module sidebar (only modules the server enables **and** the user's AA permissions allow), notification centre, settings, module manager, "what is this module allowed to do" page, per-server sign-out, diagnostics (no tokens in diagnostics output, tested).

---

## 4. First-party modules

Each module has an **AA-side counterpart** (section 5) and a **desktop-side package**. First-party modules ship inside the app bundle (signed with the app) and are managed by the same module manager as third-party ones, so the platform is exercised from day one.

### 4.1 Wormhole map (WormholeSystems / wormies)

What upstream's desktop does today: paste signatures from the clipboard (Ctrl+Alt+V), delete missing, jump auto-mapping from EVE chat-log Local lines, overlay in a screen corner, bookmark text on the clipboard, name-system window, tray. It talks only to the map server's PAT API.

Options considered

| Option | Verdict |
|---|---|
| A. Fork the GPUI app and add AA modules in GPUI | Rejected for the platform. No webview, so no practical sandbox for web modules; GPUI is poor for forms, tables and rich text; every module becomes a Rust/GPUI UI. Austin would own a UI toolkit. |
| B. Tauri host + upstream binary as a **supervised sidecar** (phase 1) | **Chosen start.** Zero reimplementation; tracks upstream; the app only adds login and token handoff. Cost: two trays and two windows unless the sidecar runs headless/overlay-only; needs the small token-input patch. First-party only; the signed package pins the sidecar binary hash. |
| C. Port headless logic into a shared Rust crate used by the core; Svelte UI; overlay as a Tauri transparent always-on-top window | **Chosen end state.** `scan.rs`, `jump.rs`, `chatlog.rs`, `alias.rs`, `classes.rs` are largely pure logic and have "change both together" ports of the website's TypeScript, so they are a natural crate. Gap: Tauri has no Wayland layer-shell, so the always-above-game overlay on Wayland (GNOME has none anyway) needs a platform helper or documented X11/XWayland behaviour. |
| D. Embed `map.example.com` in a webview (the full map) | Useful as an extra "Open map" view for the same module, with navigation locked to the map origin. Not the helper functionality. |

Auth to the map server (needs a decision, see open questions): recommended is a **token exchange**. The core presents the AA access token to a new endpoint on the Rust map server (part of the AA provider patch), which verifies it (introspection or JWKS) and returns a **short-lived, scope-limited PAT-equivalent** (`wst_...`, hashed at rest by the server, 1 h, refreshable). The sidecar (phase 1) or the native capability (phase 3) uses it as Bearer. Nothing is persisted on disk; upstream's `desktop.toml` token field stays empty.
- Alternative: map server accepts AA access tokens directly as Bearer. Simpler client, but couples every API request to AA introspection and the 60 s lifetime.

Where this lives: module id `wormhole` (first-party). Needs from AA: discovery entry advertising the map base URL and which AA permission/group gates it (so the module only appears if allowed). Needs from map server: the token-exchange endpoint (small, in the provider patch).
Effort: phase 1 sidecar integration **M** (plus **S** upstream patch); phase 3 port to crate + Svelte UI + Tauri overlay **L**; Wayland overlay story **M** (investigation first).

### 4.2 Buyback contracts (aa-buybackprogram)
- Features: list programs the user may use, price a pasted item list (clipboard), show their open/finished buyback contracts, status of payouts; for managers, list incoming contracts to review.
- Gap in AA: aa-buybackprogram is server-rendered Django views and models (programs, contracts, items). No API. The plugin must wrap the **same model/service functions the views use** (never copy pricing logic) and respect the same permissions (e.g. basic access vs manager).
- Desktop value: clipboard paste -> priced quote without leaving the game window; notification when a contract is accepted/paid.
- Writes (v1): none beyond "request a quote". Creating the in-game contract stays in EVE.
- Effort: AA endpoints **M**, desktop module **M**.

### 4.3 Fleet / AFAT
- Features: see the active fleet(s), copy the join link/form, "I'm in fleet" self-registration where AFAT supports it, list the user's recent participation, FC view of the current fatlink with fleet roster.
- Gap in AA: AFAT has views and Celery tasks; no stable REST API I can rely on. Endpoints wrap AFAT's model/service layer and check AFAT permissions.
- Desktop value: one-click participation and a "fleet started" notification; FC convenience. No ESI polling in the client.
- Risk: AFAT upgrades change models. The plugin declares the AFAT version range it was tested against and the module's manifest repeats it (section 7.2).
- Effort: AA endpoints **M**, desktop module **S–M**.

### 4.4 Timers
- Which AA app provides timers on Austin's instance is an open question (AA core timerboard vs a structure-timers plugin). The module talks to a **timers interface in the bridge plugin** with adapters per timer app, so the desktop side does not care.
- Features: upcoming timers, countdown, filter by region/type, local alarm N minutes before, optional overlay countdown (uses overlay capability), create/edit if the user has the AA permission.
- Notification: scheduled locally from fetched timers (core scheduler), so alerts work if the app is running even when the poll is slow.
- Effort: adapter + endpoints **S–M**, module **S–M**.

### 4.5 Groups and services
- Features: show groups/state, request join/leave open and requestable groups (the same rules as the AA group management views), show service status (Discord linked, etc.), link/unlink via the **browser** (open the AA page; do not collect service passwords in the app).
- Gap in AA: groups are views over `GroupRequest`/`AuthGroup` models; the plugin wraps the helper functions AA's group views use and writes an audit trail line.
- Writes: join/leave requests only; approvals stay on AA. Step-up re-auth (8.4) for any write.
- Effort: endpoints **M**, module **S–M**.

### 4.6 Notifications
- Sources: AA's own `notifications` app (title, message, level, read state), AFAT/timers events, buyback status changes, aadiscordbot hooks if useful, map-server events (via the map module).
- Transport v1: **polling** `GET /notifications?since=<cursor>` with ETag and backoff (30–60 s foreground, 5 min background). AA runs WSGI workers, so long-lived SSE/WebSocket connections from the app would pin workers; v2 option is a tiny separate push gateway (Rust/Axum or Python ASGI) fed by Redis pub/sub that AA already runs for Celery.
- Delivery: OS native notifications via the core; per-module and per-server toggles; quiet hours; read/ack state written back to AA so the web UI and app agree.
- Effort: endpoints **S–M**, core hub **M**.

### 4.7 Contacts, corptools, wiki, reporter (later)
Candidates for read-only modules, to be delivered through the generic adapter layer (section 5A, tier 1) rather than hand-built UIs unless they outgrow it: standings lookup (contacts), character audit summary and missing-ESI-scope warnings (corptools), wiki search (wiki), report an issue (reporter). Each is **S** (tier 1 manifest) to **S–M** (tier 2 adapter) once the platform and adapter layer exist, and they are the proof that both are real. corptools is the exception: keep bulk character data in the browser (5A.7). Do not build them until the first three are used.

---

## 5. What AA lacks and the bridge plugin

AA is Django with server-rendered views. Apps expose hooks (menu, URL, services), not APIs. The documented developer API is Python-level helpers. Therefore:

### 5.1 `aa-desktop-bridge` (AA plugin, Python)
- A normal AA app installed with `pip` and `INSTALLED_APPS`; mounts `/api/desktop/v1/` via **django-ninja** (typed schemas, OpenAPI at a protected `/docs`).
- **Auth**: a ninja `HttpBearer` that validates DOT access tokens (database lookup is fine at this scale), loads the user, enforces `token.is_valid(scopes)` per route. Session/cookie auth is **disabled** on this API (no CSRF surface). All writes require a scope **and** the same AA permission the web view requires.
- **Authorization rule**: scopes limit what a *client* may do; AA permissions limit what the *user* may do. A request needs both. The app hiding a module is a convenience, never the control.
- **Registry hook** (the pairing mechanism, 7.5): other AA apps (or the bridge's own adapters) register a module descriptor via an AA hook, the same style as AA's menu hooks, so "AA app model" maps directly to "desktop module model".
- **Adapters**: the general mechanism, tiers and security rules are in section 5A. For apps Austin does not control (buybackprogram, AFAT, timers app, corptools), the bridge ships adapter modules, each guarded by an import check and a tested version range, calling the app's own service/model functions. An adapter that fails its version check disables itself and reports why in discovery. Adapters could later move upstream into each app as their own hook implementations.
- Hardening: per-token and per-IP rate limits (ninja throttles), request body limits, no wildcard CORS (the app is not a browser origin; CORS is off), strict response typing, pagination everywhere, no ESI refresh tokens in any response, audit log of write calls.

### 5.2 Endpoint inventory (v1)

| Area | Endpoints (all under `/api/desktop/v1/`) | Source in AA | Scope |
|---|---|---|---|
| Core | `GET discovery` (public, signed), `GET me` (user, main character, state, groups, perms, module availability) | core auth models | `desktop.core` |
| Modules | `GET modules` (descriptors the user may see), `GET modules/{id}/package` (redirect or stream, signed) | registry hook | `desktop.core` |
| Notifications | `GET notifications`, `POST notifications/{id}/read` | `allianceauth.notifications` | `desktop.notifications` |
| Groups | `GET groups`, `POST groups/{id}/join-request`, `POST groups/{id}/leave` | group models/helpers | `desktop.groups.read`, `desktop.groups.write` |
| Services | `GET services` (status only) | services hooks | `desktop.services.read` |
| Timers | `GET timers`, optional writes | timers adapter | `desktop.timers.read`, `.write` |
| Fleet | `GET fleets/active`, `POST fleets/{id}/participate`, `GET me/participation` | AFAT adapter | `desktop.fleet.read`, `.write` |
| Buyback | `GET buyback/programs`, `POST buyback/quote`, `GET buyback/contracts` | buyback adapter | `desktop.buyback.read`, `.quote` |
| Wormhole | none to AA data; discovery points to the map server; token exchange happens on the map server | n/a | `desktop.wormhole` |

Module-owned APIs sit under `/api/desktop/v1/modules/<id>/` so the core can enforce "a module may only call its own namespace".

### 5.3 Scopes
Register custom DOT scopes with human descriptions shown on the consent screen (`desktop.core`, `desktop.notifications`, `desktop.groups.read`, ...). The app requests the **union of scopes of modules the user has enabled**, and asks for more only through a new consent when a module is added (incremental authorisation). Consent skipping (`skip_authorization`) stays off for this client.

### 5.4 Server effort
Bridge skeleton + auth + discovery + `me` + notifications **M** (1–1.5 weeks); each adapter **S–M**; registry hook and signing tool **M**; tests against a real AA container, including permission-negative tests, **M**. Do the OIDC claims addition for the map patch (groups, state, corp, alliance) as part of the same release.

### 5.5 Risks specific to the bridge
- Adapters break on third-party upgrades. Mitigation: pinned version ranges, CI against AA 5.5.x, feature flags.
- A new API on a login-critical server is attack surface. Mitigation: separate throttles, no write scopes granted by default, read-only first release, security review of every write route, deployed to the COMP test AA first.
- DOT lacks `acr`/MFA-step-up. Step-up uses `max_age` + `auth_time` (open question, 8.4).

---

## 5A. Generic adapter and porting layer (apps with no desktop module)

Austin's requirement: any AA app installed on the server should become usable in the desktop app **without** negotiating with each app's developers. The first-party modules in section 4 are hand-built adapters for the apps he cares most about; this section is the general mechanism for the long tail (and the way to build those first-party adapters faster).

### 5A.1 The problem, stated honestly
- AA apps are Django apps: models, views, templates, Celery tasks, hooks. There is **no contract** for "show this app's data to a third-party client". Anything we do is built on internals the app authors may change in any release.
- AA apps do **not** follow one permission pattern. Typical patterns seen: custom permissions in `Meta.permissions` (e.g. `app.basic_access`, `app.manage_x`), view decorators (`login_required`, `permission_required`, custom `user_passes_test`), and **row filtering inside the view or a custom manager** (rows owned by the user's characters, by their corporation, by a group, or "everything" for managers). The row filter is the part that is not machine-readable.
- Many AA pages are **JavaScript-driven** (DataTables loading JSON from an AJAX URL, modals, tabs). Stripping scripts from a rendered page often leaves an empty shell.
- Some apps make state changes on **GET** requests, or have one view that both lists and acts. A crawler or generic client that "follows links" can trigger actions.
- Any generic mechanism has two failure modes that matter more than UI quality: **leaking data a user may not see** (wrong or missing row scope) and **leaking secrets** (ESI refresh tokens, webhooks, API keys). The design is built around those, not around completeness.

Global rules for every option below (they restate section 8, specialised for adapters):
1. **Read-only by default.** Generic mechanisms have no write path at all. A write exists only as a reviewed, tested, explicit Python adapter (option C), with its own scope, step-up, audit log and rate limit.
2. **Deny by default.** Nothing is exposed unless an explicit allowlist entry exists. New models, fields, URLs or permissions added by an app update are **not** exposed until someone adds them.
3. **Fail closed.** If an adapter's version range, schema fingerprint or self-check fails, it disables itself and discovery says why. It never falls back to "expose everything".
4. **The server is the only authority.** The desktop UI hiding a feature is cosmetic. Every request needs token scope **and** the AA permission **and** the row scope.
5. **Bearer-only API.** The bridge API does not accept session cookies, so classic CSRF does not apply to it. A test asserts this. (If a rendered-page mechanism ever mints sessions, CSRF returns; see option B.)
6. **Admin opt-in.** Exposing an app, model or page to the desktop requires an AA admin action (a "Desktop exposure" admin page in the bridge, with a diff and a recorded reason). Auto-discovery produces a **report**, never a live endpoint.

### 5A.2 Always-denied data (global denylist, not overridable by any manifest or adapter config)
- Apps/models: django-esi (`Token`, scopes, callback records), `oauth2_provider` (applications, grants, access/refresh tokens, ID tokens), sessions, `auth.User` password/hash fields, the OTP/2FA models, admin log, Celery beat/results, the bridge's own tables, any "api key" or "webhook" model.
- Fields, by **name pattern** (case-insensitive): `token`, `secret`, `password`, `passwd`, `hash`, `salt`, `key` (as word or suffix: `api_key`, `private_key`, `access_key`), `webhook`, `credential`, `refresh`, `session`, `otp`, `totp`, `seed`, `signature`. By **type**: binary fields, file/image fields, and any custom "encrypted" field type. By **relation**: foreign keys or M2M to a denied model, and **any traversal** that reaches one.
- PII default-deny, overridable only per field by an admin with a recorded reason: email addresses, IP addresses and user agents, real names of non-EVE accounts, Discord IDs or tags beyond what the user already sees about themselves.
- Pattern matches the other way too: **field allowlists are explicit** (a model entry lists the exact fields). The denylist is a second net for mistakes, not the primary control.
- A scanner (5A.8) runs the denylist at manifest load and in CI; a manifest that lists a denied field is rejected, not warned about.

### 5A.3 Option A: server-side introspection in the bridge

**What it is.** The bridge walks `apps.get_models()`, admin registrations, `urlpatterns`, and menu hooks, and auto-exposes list/detail endpoints plus a generic UI.

**What introspection can and cannot see**

| Source | Gives | Does not give |
|---|---|---|
| Models | Fields, types, relations, `Meta.permissions` names, `ordering`, string forms | Which rows a given user may see; which fields are secret by meaning; computed properties; business meaning of statuses |
| `ModelAdmin` | Useful hints for list columns, search fields, filters (what the app author thinks is the summary) | **Authorization.** Admin is staff-only; its rules are not the user-facing rules |
| URL patterns | Routes, names, view callables | Reliable permission requirements: decorators wrap functions, permission names are not reliably recoverable; the view body may do its own checks |
| Menu hooks | Which apps show a menu entry, the URL name, label, and (through the hook's render logic) whether the **current user** sees it | Anything beyond the app's front door |

**Security issues**
- **Permission leakage by generic model exposure** is the core risk. If "may view this model" is derived from Django's model permissions (`view_x`) or from the app's custom permission, then a user with that permission would get **every row**, even where the app's own views show only their own rows or their corporation's. Introspection cannot infer the row filter. A "safe" generic endpoint therefore needs a **row-scope rule per model**, which cannot be auto-discovered, only declared.
- **Object-level permissions**: some apps rely on `django-guardian`-style or manager methods (`Model.objects.visible_to(user)`). The generic layer can only call a manager method that is **named in an allowlist entry**; it must never assume `objects.all()`.
- **Filter and sort oracles**: if a client may filter or order by a field it cannot see, it can deduce hidden values. Filters, sorts and search are limited to exposed fields, with an operator allowlist (`eq`, `in`, `icontains`, range) and no arbitrary lookup paths.
- **Relation traversal** can reach denied models or other users' data; only declared joins are followed, with a depth and join budget.
- **Counts and aggregates** leak existence; they are computed over the row-scoped queryset only.
- **Cost**: unbounded list/detail queries are a denial-of-service route on a login-critical server. Hard page-size caps, statement timeouts and a per-token query budget.
- **Writes and CSRF**: not offered. (Admin-like create/update is out of scope forever for generic mechanisms.)
- **Sensitive fields**: handled by 5A.2; the introspector must never even *load* denied models into its report output.

**Breakage on upstream updates**
- Field/model renames or removals: the exposure entry points at something missing; load-time validation fails and the entry disables itself (fail closed). Good.
- New fields: invisible until allowlisted (safe). New sensitive fields: stay hidden (safe).
- **Silent semantic changes** (status codes, filtering rules in a view that changed): undetectable by structure. Row-scope rules based on model fields keep working but may stop matching what the app's views do. This is the dangerous case; mitigation is a contract test per exposure that compares the adapter's result with the app's own view on the same fixtures, run in CI against each tested app version.
- A **schema fingerprint** (hash of exposed models' field names and types, plus the app version) is stored with each exposure. Mismatch means disabled until re-approved.

**Effort**: introspection report tool **M**; fingerprinting and load-time validation **M**; generic query engine with row-scope vocabulary **L**; admin review UI **M**; the generic desktop UI is shared with option D (5A.6).

**Fit with the signed-module system**: introspection itself is server-only. Its output is **data** (descriptors) consumed by a first-party signed "generic viewer" module (5A.7). No server-supplied code ever runs in the desktop.

**Verdict**: **do not run it live as a free-for-all.** Use it as **discovery and review tooling** that proposes declarative manifests (option D), and as the validation engine (fingerprint, denylist, scope-rule checks). Used that way it is valuable and safe.

### 5A.4 Option B: server-rendered page fallback (and how it compares to just opening the browser)

**Variants**
- **B0, baseline: open the app's page in the system browser.** The desktop launcher lists apps from menu hooks (the user's own permissions already decide what is shown) and opens `https://auth.example.com/<path>`. The user already has, or gets, a normal AA session in the browser. Full fidelity (JavaScript, forms, writes, CSRF handled by the app itself), full AA security model unchanged, no new server code beyond the launcher list.
- **B1, sanitized server-rendered fragment in a module webview.** The bridge executes the app's own Django view for the user and returns sanitized HTML; the module shows it under CSP `script-src 'none'`.
- **B2, embed the real AA site in a webview** (navigation locked to the AA origin, no IPC capabilities). Best fidelity, but the user must hold an AA **session** inside the app. That conflicts with "login only in the system browser" (WebAuthn/YubiKey and password managers in embedded webviews are unreliable) and would require **token-to-session minting** on the server. Not recommended.

**How B1 would work and what goes wrong**
- Calling a view function directly with a synthetic request skips AA's middleware (session, messages, CSRF, locale) and context processors that templates assume; views that use `request.session` or `messages` break. Running the **real middleware stack** needs a session for the user, i.e. minting a server session from a bearer token. That turns a narrowly scoped token into a **full web session for that app's views**, including write views and anything reachable by GET.
- Mitigations if attempted anyway: GET only, an **allowlist of URL names** (never follow links automatically; links not on the list open in the browser with a confirm), session created per request and never returned to the client, a dedicated throwaway session with no cookies exposed, a response audit log. Still, **GET views with side effects** exist in the wild, so each allowlisted view needs a human to confirm it is side-effect free.
- Sanitization is an allowlist job (a maintained allowlist sanitizer such as a Rust/ammonia-class library, not regex/blacklist): strip scripts, event handlers, forms and inputs (so no hidden CSRF tokens leave the server), iframes, objects, `<link>`, `<style>`, inline styles, `javascript:`/`data:` URLs, SVG scripting, meta refresh; rewrite links; proxy images through the core or drop them (tracking pixels, IP leaks, SSRF).
- The CSP is the **second layer**: `default-src 'none'; script-src 'none'; style-src 'self'; img-src 'self'` (images only via the core's proxy), so a sanitizer bypass still cannot execute script. Styling comes from a bundled stylesheet, not from the server, so layout is approximate.
- **Quality**: pages that depend on JavaScript data loading (DataTables and similar) come out empty or broken. In AA that is a large share of pages. Some such pages' AJAX **JSON endpoints** could be allowlisted as data and shown by the generic table (option D), which is not B but an adapter with extra steps.
- **Permission correctness is the one big plus**: the page is what the user sees in the browser, so no new row-scope logic. The minting and allowlist machinery, though, adds a new privileged path.
- **Writes/CSRF**: none; forms are stripped.
- **Breakage on upstream updates**: lowest (templates are the app's own). Failure modes: a URL name vanishes (fails closed), a template now needs a script (renders empty), a GET view gains a side effect (dangerous and silent).
- **Fit with signed modules**: a first-party "page viewer" module, one origin per exposed page set; the sanitized fragment is data. Same sandbox rules as any module.

**Comparison with the browser**

| | B0 open in browser | B1 sanitized fragment in app | B2 embedded site |
|---|---|---|---|
| Fidelity (JS, forms, writes) | Full | Low to medium (read-only, no JS) | Full |
| New server attack surface | None (launcher list only) | Session-minting path, per-view allowlist, sanitizer | Session-minting path |
| Security model | AA's own, unchanged | New and subtle | New and subtle, login in webview |
| Effort | **S** | **M–L** (the minting/allowlisting is the hard part) | **L** |
| Value over B0 | n/a | Glanceable read-only pages and notification deep-links inside the app; no context switch | Same, plus interactivity |
| Offline/cache | n/a | Possible, but caching rendered pages on disk is **not** done | No |

**Verdict**: **B0 always, B1 optional and late, B2 no.** The honest comparison is that for most AA pages the browser is better than a stripped copy. B1 only earns its keep for a few simple, static, read-only pages, and only after a human reviews each URL name. B0 costs almost nothing and gives **every installed app a presence in the desktop app on day one**.

### 5A.5 Option C: per-app adapter shims we maintain

**What it is.** Small Python adapter modules inside the bridge (or in a sibling package) that call the target app's own models and service functions and expose a few hand-designed endpoints, as already planned for buyback, AFAT and timers (4.2 to 4.4, 5.1).

**Security**
- **Best of the four**: queryset scoping is explicit and reviewed; permission checks reuse the app's own helpers (`user.has_perm`, `visible_to(user)`, its service functions) rather than guessing.
- Object-level permissions are handled in code where they are actually understood.
- **Writes only here.** Each write endpoint is individually reviewed, has its own scope (`desktop.<app>.write`), requires the same AA permission as the web action, requires step-up for sensitive ones (8.4), is idempotent where possible, is rate-limited, and is audited. The API is bearer-only so cookie-borne CSRF does not exist; the residual risk is a stolen token, which the scope, step-up and short token lifetime address.
- Sensitive fields: the adapter never serializes a model; it builds typed response schemas field by field, so a new column cannot leak by accident. The same scanner runs in CI.
- Risk: more code, in-process, on a login-critical server; a bug is a server bug. Mitigations: tests, review, the adapter lives behind the exposure toggle, no imports at load of apps that are not installed.

**Breakage on upstream updates**
- Adapters import the app's internals, so they are the **most fragile** to refactors, but the failure is **loud and safe**: each adapter declares `tested_with` ranges per app; at startup and at image build the bridge compares the installed version; mismatch or `ImportError` disables only that adapter, and discovery reports `disabled: app version out of tested range`.
- CI matrix: the Austin AA image plus the newest release of each adapted app, with the positive/negative permission tests; a nightly job that reports "adapter X untested with Y vN".
- Austin controls the image (custom Dockerfile with pinned plugin versions), so the practical rule is: **no app upgrade ships unless the adapter check passes** (a management command run during the build).

**Scaffolding by codegen or an AI-assisted tool** (development time only; **never at runtime**)
- Input: the app's source (installed package or repo checkout): `models.py`, `views.py`, `urls.py`, `auth_hooks.py`, permission names from `Meta.permissions` and decorators, existing tests, menu hook.
- Output: a **draft** adapter, a draft declarative manifest (D) where possible, a typed response schema, and **generated tests**: for each endpoint, (1) a user without the permission gets 403; (2) user A cannot see user B's rows (and a corp-mate/alliance-mate behaves as the app's own view does); (3) denylisted fields never appear in any response; (4) results equal the app's own view for the same fixtures; (5) the adapter disables itself on a faked version mismatch.
- Rules: the scaffolder's output is **untrusted code until a human has read it**; it runs offline, outside the AA host; the generated tests are the gate, not the model's confidence; the tool must treat the target's source as untrusted input (comments or docstrings can contain instructions, so the tool's output is diffed and reviewed, and the tool has no network or write access outside its workspace); hallucinated permission names are caught by the permission tests running against the real app.
- Licensing: an in-process adapter imports the app's code; app licenses vary (MIT, GPL, AGPL). The bridge's license must be compatible with the apps it adapts. **Open question** (section 10).

**Effort**: per adapter **S–M** after the pattern exists (a read-only adapter for a simple app is about a day; one with write actions and tests about a week); scaffolder tool **M–L** for a decent first version; ongoing maintenance about hours per upstream release per adapted app.

**Fit with the signed-module system**: server-side Python is trusted server code, not a module. The paired desktop side is either the generic viewer driven by the adapter's descriptors (read-only apps) or a dedicated signed module (7.5) when the UI needs more than tables and detail cards.

**Verdict**: this is the **escape hatch and the only home for writes**. Keep it small; prefer D whenever the app can be described declaratively.

### 5A.6 Option D: declarative adapter manifests (YAML)

**What it is.** A small, strictly validated YAML (or JSON) document per exposed model or view-set that tells a **fixed, audited engine** in the bridge what to expose, with no code in the manifest. The engine produces the REST endpoints and a UI descriptor that the generic viewer renders.

Sketch of what a manifest declares (shape only, not code):
- `app` and `tested_with` version range; `schema_fingerprint` of the exposed models.
- `entities`: for each, the model, `permission` (AA permission required), **`row_scope`** (from a closed vocabulary), `fields` (exact allowlist with label, type, format), `list` (default columns, sortable and filterable fields from the exposed set), `detail` (sections, related lists via declared joins), `search` fields.
- `row_scope` vocabulary: `own` (path from the model to the AA user/character/ownership), `corporation_of_user`, `alliance_of_user`, `group_member(path)`, `manager_method(<name on a per-app allowlist>)`, `all_with_permission`. Anything else is not expressible; it moves to option C.
- `actions`: **none** in the generic engine; a declared action must name an option C adapter function.
- `links`: deep-link to the AA web page for that object (opens in the browser, option B0).

**Engine safety properties** (what makes this safer than ad-hoc generic exposure)
- Compiles manifests into ORM queries only from **validated field paths** (checked against the real model metadata at load); no raw SQL, no `extra`, no user-controlled lookup strings beyond the allowlisted `field`+`operator`.
- Closed vocabulary for row scopes; every endpoint is `queryset = scope(user)` then filters, so there is no code path that skips scoping. A unit test enumerates every route and asserts a scoped queryset.
- Typed serializers (text, number, datetime, duration, short enum/badge, EVE entity reference, ISK, system/region reference), all output as data, **text is plain text** (HTML escaped; markdown only through a server-side sanitizer or not at all).
- Page size, join, and time budgets; no export-everything endpoint.

**Security issues, option by option checklist**
- Permission leakage: bounded by the `row_scope` requirement; an entity without one fails validation. Unknown or ambiguous scope means "not exposed".
- Object-level permissions: expressed through the vocabulary or an allowlisted manager method; otherwise use option C.
- Sensitive fields: denylist enforced at load (5A.2) and field lists are explicit.
- Writes/CSRF: none by design.
- **Manifest as an attack vector**: a manifest from another party could expose rows. Manifests are loaded only from the bridge's own package or from a **signed adapter pack** (same publisher-key trust as 7.4) **and** only become active after an AA admin approves the exposure in the admin page (default deny). Registry-distributed adapter packs are therefore a convenience for authors, never an automatic switch.

**Breakage on upstream updates**
- Fingerprint and version range mismatch disable the entity; a nightly/pre-deploy `check` command loads every manifest against the installed models and reports (missing field, type change, new field not in manifest, new `Meta.permissions` not mapped).
- Because manifests are data, repair is usually editing one line, not Python. This is the cheapest option to maintain per app.
- Same semantic-drift risk as A (an app changing its view's filtering without touching models); the same contract test (compare to the app's view on fixtures) applies, and is optional for simple apps.

**Effort**: manifest schema and validator **M**; engine **L**; generic UI components (table with sort/filter/paging, detail card, key-value, badge/status, timeline, simple chart, EVE entity links with icons, copy buttons) **L**; per-app manifest **S** (hours to a day with the scaffolder/introspection report); admin approval UI is shared with A (**M**).

**Fit with the signed-module system**: the generic viewer is one **first-party signed module** (id like `core.generic-viewer`, tier "normal" permissions only: `api` to the bridge's `/generic/` namespace). It renders descriptors that are **data validated against a schema on the client** (unknown component types are ignored, string length caps, no HTML). The server can describe tables and cards, never ship script. The server's discovery document lists exposed entities and is covered by the existing server publisher-key signature (2.4).

**Verdict**: **the core of the porting layer.** Declarative, reviewable, fail-closed, cheap per app, and fits the sandbox without any special case.

### 5A.7 Recommended layered approach

| Tier | What | Applies to | Writes? | Effort |
|---|---|---|---|---|
| **0. Launcher** | Every installed app that has a menu hook appears in the desktop app (permission-aware via the hook's own checks); opens the page in the system browser. Deep links from notifications and from tier 1 detail cards go to the right page. | All apps, day one | No (browser handles it) | **S–M** |
| **1. Declarative read-only entities** | Option D engine plus generic viewer. Option A as the **introspection/report/validation tool** that proposes manifests; admin approves each exposure. | Apps with plain list/detail data (contacts, reporter, wiki indexes, parts of corptools, small plugins) | No | **L** once, **S** per app |
| **2. Python adapters** | Option C, scaffolded by the dev-time tool, tested, reviewed. Provider functions can plug into tier 1 for computed columns. | Buyback quote, AFAT participation, timers, groups (section 4), anything with writes or row scopes that tier 1 cannot say | **Yes, explicit only** | **S–M** per app |
| **3. Rendered page (optional, late)** | Option B1, per allowlisted URL name, GET only, `script-src 'none'` | A few static read-only pages where tier 1 is awkward | No | **M–L**, decide later |
| not planned | A as live auto-expose; B2 embedded site | | | |

Why this order: tier 0 is nearly free and gives full coverage; tier 1 turns a one-week-per-app job into a one-day job without letting the generic code touch authorization semantics it does not understand; tier 2 absorbs everything that needs real logic and is the only place for writes; tier 3 is a "maybe" that must justify itself.

**Proposed triage of Austin's apps** (to validate against the real code, not assumed):
- Tier 2: aa-buybackprogram (quote logic, manager views), AFAT (participation action), the timers app (permission nuance).
- Tier 1: contacts (standings list), reporter, wiki (page index and links; page bodies via browser), summary parts of corptools that are corp-scoped.
- Tier 0 only (initially): aadiscordbot, package monitor and other admin-style pages, eve-sde, anything staff-only. corptools' bulk character data stays in the browser: it is large, mixes ESI-derived personal data with corp-level permissions, and is the highest-risk place for a generic exposure to leak.

**Effects on the rest of the design**
- The bridge gains an **adapter registry** (hook, section 7.5) with three adapter kinds: `link` (tier 0), `manifest` (tier 1), `python` (tier 2).
- Discovery (2.4) reports per-adapter `status: ok | disabled(reason) | needs-approval` and the tested app version.
- New scopes: `desktop.generic.read` (tier 1, restricted to the `/generic/` namespace, still subject to AA permissions and row scope) and per-app scopes for tier 2.
- The core's module manager treats the generic viewer like any other module (signed, versioned, revocable).

### 5A.8 Tooling
- **`desktop_adapters report`** (management command): lists installed apps, models, fields, permissions, menu hooks, URL names, flags denylisted candidates, proposes a draft manifest. Output goes to the admin page and a file; nothing is exposed.
- **`desktop_adapters check`**: loads every manifest/adapter against installed versions; used in CI, in the image build, and at startup. Non-zero exit on any failure.
- **Contract and permission test kit**: factory users (no perms, perm only, other user, corp-mate, alliance-mate, manager), a runner that executes each exposure against them and against the app's own view, and a denylist scanner over every serialized response.
- **Scaffolder** (dev-time, offline, AI-assisted allowed, output reviewed): 5A.5.
- All tools are read-only against the database and run against a test AA, not the live one.

### 5A.9 Risks of the adapter layer (summary)

| Risk | Option(s) | Mitigation |
|---|---|---|
| Row-scope mistake leaks other users' data | A, C, D | Mandatory scope per entity, scoped-queryset-only engine, negative tests with other-user fixtures, admin approval, review of every scope rule |
| Secret/PII exposure through a field | A, D | Explicit field allowlists, non-overridable denylist, response scanner in CI |
| Silent semantic drift after app update | A, C, D | Fingerprint + version range, contract tests against the app's own views, "no upgrade ships unless `check` passes" |
| GET views with side effects triggered by a generic fetch | B1 | Per-view human review, no link following, GET-only allowlist; otherwise don't do B1 |
| Token-to-session minting | B1, B2 | Not recommended; if B1 is done, throwaway sessions, no cookie leaves the server |
| Sanitizer bypass | B1 | Allowlist sanitizer plus `script-src 'none'`, no forms, no remote images |
| DoS from generic queries on a login-critical server | A, D | Page and join caps, statement timeouts, per-token query budgets, throttles |
| AI-scaffolder mistakes or prompt injection from app source | C | Dev-time only, offline, drafts only, generated permission tests as the gate, human review |
| License incompatibility from in-process imports | C | Decide the bridge license early (section 10) |
| Maintenance burden grows with app count | C, D | Tier 1 first; only add tier 2 for apps Austin uses; drop adapters for unused apps |

### 5A.10 Effort summary for the layer

| Item | Size |
|---|---|
| Tier 0 launcher (menu hook introspection, permission-aware list, browser open, discovery entries) | **S–M** |
| Exposure model, admin approval page, denylist, fingerprinting, `report` and `check` commands | **M–L** |
| Declarative engine and manifest validator (tier 1 server) | **L** |
| Generic viewer module and components (tier 1 client) | **L** |
| Test kit and denylist scanner | **M** |
| Scaffolder (dev-time) | **M–L** |
| Per tier-1 app manifest | **S** each |
| Per tier-2 adapter | **S–M** each (writes: M) |
| Tier 3 rendered page (optional) | **M–L** |
| **Core of the layer (tiers 0–1 plus tooling)** | about **7–10 weeks** one developer, overlapping the module platform |

---

## 6. Technology

| Concern | Choice | Notes |
|---|---|---|
| Shell | **Tauri 2** (Rust core) | Matches upstream's Rust; webview isolation per module; capability system; maintained updater plugin with mandatory signatures; Windows (WebView2), Linux (WebKitGTK), macOS (WKWebView). |
| UI | Svelte 5 + TypeScript, Vite, static build only | Same family as the upstream website; no SSR, no Node at runtime. |
| HTTP | reqwest + rustls, `webpki`/platform verifier | Same approach as upstream's `ureq` with platform-verifier. Pin nothing at the TLS layer for AA (certificates rotate); pin the **publisher key** instead (7.4). |
| Keychain | `keyring`-class crate behind an internal trait | See 2.3. |
| Local data | SQLite with an encrypted-value layer (XChaCha20-Poly1305, key in keychain) or plain SQLite with only non-sensitive cache | Decide in phase 0; default is "cache holds nothing sensitive". |
| Packaging | Tauri bundler: MSI/NSIS, AppImage + `.deb`, DMG | Upstream uses cargo-packager; either is fine, pick the one with the stronger updater story (Tauri's). |
| Updater | Tauri updater plugin: signed (minisign) artifacts, manifest JSON, HTTPS | Public key compiled in. Two keys supported at once to allow rotation. |
| Multiple webviews | Tauri multiwebview support has been gated behind an **unstable** feature flag. **Verify its status on the current Tauri 2 release before committing**; if it is still unstable, fall back to **one window per module** (a normal supported pattern) rendered in the shell via a window-per-tab or detached windows. |

Why not stay on GPUI: see 4.1 option A. Why not Electron: a bundled Chromium plus Node is a larger update and attack surface for no benefit here. Why not Flutter/Qt: the plugin model wants web content isolation and Austin's frontend is already Svelte.

### 6.1 Code signing and release
- **Windows**: Authenticode. Options are an OV/EV certificate or Azure Trusted Signing (availability depends on country/organisation type; unchecked for Austin). Unsigned is allowed only in dev builds. Upstream is unsigned (SmartScreen warning); do not copy that for a tool that holds login tokens.
- **macOS** (nice to have): Developer ID + notarization (US$99/yr). Without it, users must override Gatekeeper; ad-hoc only for contributors.
- **Linux**: AppImage and `.deb` with detached signatures, SHA256SUMS signed with the release key, and updater minisign signatures. A Flatpak is a later option (also gives a Secret portal).
- **Update signing key** (minisign): generated offline, stored encrypted, backed up, **separate from the module-signing keys**, never in CI secrets for forks. Two public keys compiled in so rotation is possible. Losing it strands installs (upstream says the same).
- Release flow: reproducible-ish CI build -> artifacts -> sign **on a trusted machine, not in CI**, or in CI with a protected environment requiring manual approval and a hardware-backed key where possible (a YubiKey 5 with a recent firmware can hold an Ed25519 key; wiring that to minisign-format signing is extra work, so the plan is an encrypted offline key first, hardware key second).
- Supply chain: `cargo deny`/`cargo audit`, lockfiles committed, `npm ci` with `--ignore-scripts`, a pinned toolchain, dependency review for the keychain, updater and archive crates, SBOM per release.
- Update channels: `stable` and `beta`. Downgrade is refused (monotonic version check) except through an explicit manual reinstall.

---

## 7. Module (plugin) system

Austin's requirement: install apps/modules like AA's app model. AA's model, which this mirrors: a Python package with a hook registry, installed by an admin, enabled in settings, permissions defined by the app, migrations on upgrade. Here: a signed package, installed by the user (within what the server allows), permissions declared in a manifest and approved, updated/uninstalled by the module manager.

### 7.1 Package format (`.aamod`)
A zip (or tar+zstd) with fixed layout. **No executable native code in third-party packages.**
```
manifest.json           (the only file the installer parses before verification passes)
manifest.sig            (detached Ed25519 signature over manifest.json bytes)
files.sha256            (listed inside manifest.json, see below)
ui/index.html           entry
ui/**                   static assets only: html, css, js, wasm, images, fonts, json
LICENSE, CHANGELOG.md   optional
```
`manifest.json` carries a `files` map of `path -> sha256` and sizes; **the signature covers the manifest, and the manifest covers every file**, so one signature protects the whole package. Maximum compressed/uncompressed size and file count are enforced before extraction (zip-bomb defence).

### 7.2 Manifest (draft schema)
```jsonc
{
  "schema": 1,
  "id": "example.buyback",                 // publisher.name, [a-z0-9.-], 3..64, unique per publisher
  "name": "Buyback",
  "version": "1.4.0",                        // semver, monotonic per id
  "publisher": { "name": "Example Corp", "key_id": "fp:..." },
  "description": "Price a pasted item list and track contracts.",
  "min_app_version": "0.3.0",
  "desktop_api": "^1",                       // module bridge API version
  "requires": {
    "aa_bridge": ">=0.2,<0.4",               // aa-desktop-bridge
    "aa_plugins": { "aa-buybackprogram": ">=3.0,<4.0" },
    "services": []                           // e.g. "wormholesystems"
  },
  "server_api": {                            // paired AA app, see 7.5
    "namespace": "modules/example.buyback",
    "scopes": ["desktop.buyback.read", "desktop.buyback.quote"],
    "aa_permissions_hint": ["buybackprogram.basic_access"]   // UI hint only; server enforces
  },
  "permissions": {                           // client-side capabilities, user-approved
    "storage": { "quota_kb": 1024 },
    "notify": true,
    "clipboard": { "read": "on-user-gesture", "write": true },
    "hotkeys": [ { "id": "quote", "default": "Ctrl+Alt+Q" } ],
    "dialogs": ["open"],                     // native pickers only, no path access
    "open_external": ["https://auth.example.com"],
    "net": [],                               // extra https hosts, empty by default
    "events": ["notifications:buyback"]      // topics the core may deliver
  },
  "entry": "ui/index.html",
  "csp_extra": null,                         // not allowed to weaken the base CSP; reserved
  "files": { "ui/index.html": { "sha256": "...", "size": 1234 } },
  "min_signature_time": "2026-11-26T00:00:00Z",   // signed timestamp for freshness/rollback
  "expires": "2027-11-26T00:00:00Z"                 // signature expiry; app refuses stale packages
}
```
Permission tiers (shown at install): **normal** (storage, notify, clipboard.write, open_external to the home server), **elevated** (clipboard.read, hotkeys, extra `net` hosts, dialogs), **first-party-only** (chat-log, overlay, sidecar, native). Third-party modules cannot request first-party-only permissions; the installer rejects the manifest outright.

### 7.3 Lifecycle
- **Install** from: (a) server-advertised list, (b) optional registry, (c) local file (`Install from file`, still signature-verified, shown with an "off-registry" warning). Steps: download to temp (size cap, https only) -> verify signature **first** against trust anchors (7.4) -> parse manifest -> check `min_app_version`, `desktop_api`, `requires` against the connected server's reported versions -> show permission sheet with the diff of what the module can do -> user approves -> verify per-file hashes while extracting into a fresh temp directory with sanitised paths (7.6) -> atomic rename into `<data>/modules/<id>/<version>/` -> write install record -> activate.
- **Update**: check on connect and daily. Show changelog and **permission diff**; any added permission or changed publisher key requires fresh consent. Only forward versions; the previous version is kept for one-click rollback until the new one starts cleanly (rollback does not bypass the monotonic floor stored in the install record, except by an explicit user "downgrade" action that still requires a valid signature and a non-revoked version).
- **Uninstall**: delete package directory, optionally delete module storage (ask, default delete), remove its scope from the next token request, revoke its cached grants, remove hotkeys, notifications and scheduled alarms.
- **Disable**: keep files, stop webview, drop capabilities.
- **Server-side removal**: when the connected AA stops advertising a module (or the user loses the permission), the module is hidden and **suspended** immediately; files stay until the user removes them.
- **Revocation**: the signed discovery document and the registry carry a `revoked: [{id, version, reason}]` list; revoked modules are stopped and not started again. Revocation is checked at launch and on poll, and the list is itself signed. If the revocation list cannot be fetched for more than N days the app warns (it does not silently trust forever).

### 7.4 Discovery and trust (signatures are mandatory; no unsigned path)
Discovery sources
1. **Server-advertised modules** from the connected AA's discovery/`modules` endpoints (primary, per-server).
2. **Optional registry**: a static signed index at `https://registry.example.com/index.json` (listing, hashes, signatures; no accounts, no server logic). Off by default; the user adds registries explicitly, like adding a package source.

Trust anchors (a module installs only if its signature verifies against **at least one anchor that applies to where it came from**):
- **First-party key**: compiled into the app. Signs bundled modules and anything Austin publishes as the app.
- **Server publisher key**: per server profile, **pinned on first add** after the user (or an invite link) confirms the fingerprint, stored locally, changeable only through an explicit re-pin flow that shows both fingerprints. Used to verify that server's discovery document and packages that server distributes.
- **Registry key**: pinned when the registry is added.
- A package that comes with a **different** publisher than the anchor it was verified against is an error. A module's `publisher.key_id` must match the anchor that verified it, and the stored key id is compared on every update (key continuity).

Rules with no exceptions
- No unsigned packages, no "install anyway", no environment variable, config flag, dev build switch or command-line argument that skips verification in release builds. A **developer mode** exists only in debug builds compiled with an explicit cargo feature, and refuses to run if a production server profile exists.
- Verification uses a minimal, well-reviewed implementation (Ed25519 via a single crate, strict signature verification, no algorithm negotiation, no multiple formats).
- Signature expiry and freshness (`expires`, signed timestamp) enforced against local time with a small tolerance, plus a monotonic version floor, so an attacker cannot replay an old vulnerable signed module.
- Signing happens on the publisher's machine with a tool (`aadesktop-sign`, a small CLI shipped with the bridge plugin or separately) using an encrypted key (passphrase via Argon2id params like 8.3); hardware-backed later.

Honest risk: if the **server publisher key** is on the AA server itself, an AA server compromise can ship modules (inside the webview sandbox, see 7.6, and only with permissions the user approved, but still a risk). Mitigation: keep the module-signing key **off** the AA host (signed offline and uploaded as pre-signed artifacts; the server only stores and serves them), and keep the update key separate again.

### 7.5 Pairing: how an AA app and its desktop module go together
One idea: **an AA app that wants a desktop UI registers a descriptor with the bridge, the same way it registers a menu hook, and the descriptor points at a signed desktop package and a namespaced API.**

Server side (AA app or bridge adapter)
- `@hooks.register("desktop_module_hook")` returns a `DesktopModule` descriptor: `id`, `version` of the package it serves, path to the stored signed `.aamod`, `required_aa_permissions`, `scopes`, `min_bridge_version`, and a ninja `Router` mounted at `/modules/<id>/`.
- The bridge builds `GET /modules` for the **current user**: only modules whose AA permission checks pass, which makes "installed-for-this-user" an AA-managed decision (grant a permission in the normal AA admin and the module appears in the user's app).
- Version negotiation: discovery reports the bridge version and the versions of paired AA apps. The module manifest `requires` is checked **by the client before install** and **by the server on each call** (`X-Module-Version` is advisory; the server responds `426`-style "module too old/new" with a message the shell displays).
- Schema contract: the module's API is described by the router's OpenAPI document served at `/modules/<id>/openapi.json`; CI in the AA app checks the stored package's declared API version against it.
- Migrations: server API changes are additive within a major; breaking changes bump `desktop_api` or the module's server namespace version, and the old package stays valid until the server stops advertising it.

Apps with no desktop module of their own are surfaced by the **adapter registry** (section 5A): the same hook mechanism carries `link`, `manifest` and `python` adapter kinds, and the generic viewer is a first-party signed module that renders their data descriptors. Pairing therefore does not require the target app's developers to do anything.

Client side
- The module uses only the bridge: `api.fetch(method, path, body)` with the path restricted to its own namespace; the core adds the token and enforces scopes.
- First-party modules in section 4 are built exactly like this, one per AA adapter.

### 7.6 Sandboxing and isolation
Layers, from weakest to strongest assumption:

1. **Separate webview (or window) per module and per server**, own origin `https://<module-id>.<server-profile>.module.localhost` served by the core's custom-scheme handler from the verified package directory. Cookies, localStorage and IndexedDB are per origin, and the core also clears them on uninstall. Not an iframe inside the shell page: an iframe shares the parent webview's IPC surface and process more closely, and Tauri's permission model is organised around webviews/windows, so the supported isolation unit is the webview.
2. **No Tauri API for the page.** Module webviews get **no** default permissions; the capability file lists only the single brokered command (`module_call`) for modules' labels. The Rust handler looks up the caller by webview label, loads that module's **approved permissions**, and checks each call. Prefer Tauri's isolation pattern so the IPC channel is encrypted/validated by an isolation frame.
3. **Strict CSP** on every module response (set by the core, the manifest cannot weaken it):
   `default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; font-src 'self'; connect-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; worker-src 'self'; manifest-src 'none'; media-src 'self'; frame-ancestors 'none'`
   (`'wasm-unsafe-eval'` only if the module declares WASM; never `unsafe-inline`/`unsafe-eval`; Trusted Types required: `require-trusted-types-for 'script'`). Plus `Referrer-Policy: no-referrer`, `Permissions-Policy` denying camera, mic, geolocation, USB, serial, clipboard (core-mediated only), and `Cross-Origin-Opener-Policy`/`Cross-Origin-Embedder-Policy` same-origin.
4. **Navigation lock**: `on_navigation` allows only the module's own origin; new windows and `target=_blank` are denied; external links go through `open_external`, https only, allow-listed hosts from the manifest, with a confirm dialog showing the final host. `javascript:` and `data:` navigations denied.
5. **Capability-scoped bridge** (the full list; anything else does not exist):
   - `api.fetch` to the module's own server namespace, only the scopes the module declared and the user approved, response size and rate limited, JSON only, no redirects off-origin, no headers set by the page except `Content-Type`/`Accept`.
   - `net.fetch` to declared extra https hosts only, via the core: SSRF defences (resolve once and pin, deny loopback/link-local/private ranges and non-https unless declared, no credentials ever attached, cap size/time).
   - `storage.kv` (per-module quota, per-server partition, JSON values, no paths).
   - `clipboard.write`, `clipboard.read` only inside a user gesture or a hotkey event the module registered, size capped; reading can be revoked at any time.
   - `notify`, `hotkeys` (user can see and rebind every binding; conflicts with other modules are rejected, not overridden), `dialogs.open/save` (the **user picks**; the module receives bytes up to a size cap or a one-shot write handle, **never a path**), `events.subscribe(topic)` for topics declared in the manifest, `session.info` (display name, main character, groups; no tokens).
   - **There is no file-system API and no `fs` scope at all.** Do not ever add a glob, a `**`, `$HOME`, `$DOWNLOAD` or similar to any capability. (Rocketencrypt's review: an `fs` scope over the whole drive turned any script injection into full read/write. The module system's rule is "a module has no filesystem".) The module's own files are served read-only by the custom scheme from the verified directory.
6. **Package extraction hardening** (path sanitisation, same family of bug as the rocketencrypt decrypt-to-arbitrary-path issue): extract only after signature verification; reject absolute paths, `..`, drive letters, UNC paths, backslashes, NUL, control chars, symlinks and hardlinks, duplicate entries, names differing only by case or Unicode normalisation, Windows reserved names (`CON`, `NUL`, ...), alternate data streams (`:`), trailing dots/spaces, and anything not listed in the manifest `files` map; cap depth, count, per-file and total size and expansion ratio; extract into a new directory and `rename` atomically; canonicalise and **re-check the final path is inside the module directory** before every write. Module ids are validated against a strict regex before they ever become a path component.
7. **Resource limits**: webview memory/CPU watchdog (kill and mark "crashed" after repeated violations), call rate limits per module, concurrent call caps, request timeouts.
8. **Audit and visibility**: a per-module activity log (permission checks, denied calls, network destinations), a "what can this module do" page, a kill switch per module, and a global "disable all third-party modules" switch.
9. **Process isolation caveat**: webviews of one app typically share a browser process family; this is **origin-level isolation, not an OS-level sandbox**. A WebView engine 0-day remains a risk. Mitigations: keep WebView2/WebKitGTK updated (the app warns when the system WebView is old), no remote content at all in modules, and phase 5 evaluates a WASM-component runtime (Wasmtime with a WIT-defined host interface) for module logic that does not need a UI, which would give a true capability sandbox.

First-party **native** capabilities (chat-log tailing, global hotkeys beyond declared ones, overlay, sidecar) are **not** reachable from third-party modules except through narrowly defined, user-confirmed services, for example "mapped jump" events delivered to a module that declared `events: ["wormhole:jump"]`.

### 7.7 Security risks of the module system (honest list)

| Risk | Why it matters | Mitigation |
|---|---|---|
| Malicious or compromised module | Runs JS with whatever the bridge allows | Mandatory signatures, permission sheet and diff, no fs, no direct network, CSP, kill switch, revocation |
| Compromised AA/publisher key | Attacker ships signed modules | Keep signing key off the AA host, key continuity checks on every update, expiry, revocation, pinned fingerprints |
| Rollback of a signed vulnerable module | Old valid signature replayed | Monotonic version floor, signed timestamp/expiry, revocation list |
| Capability confusion / confused deputy | A module tricks core into acting for another | Caller identity from the Rust side (webview label), per-call permission lookup, no ambient authority, namespaced API paths |
| Clipboard exfiltration or injection | Scan/quote flows touch the clipboard | `clipboard.read` only on user gesture or registered hotkey; visible indicator; size cap; revocable |
| Hotkey hijack | Global hotkeys can snoop or collide | User-visible bindings, no raw key capture, conflicts rejected |
| WebView/engine vulnerabilities | Sandbox is not OS-level | No remote content, update nag for system WebView, small API surface, WASM runtime later |
| Update channel compromise | RCE at app level | Minisign updater with offline key, two-key rotation, signed manifests, HTTPS, version floor |
| Archive attacks (zip-slip, bombs, symlinks) | Writes outside module dir | 7.6 #6, tested with a hostile-archive corpus |
| Registry poisoning / typosquatting | Wrong module id installed | Registries opt-in, signed index, publisher shown prominently, id regex and confusable detection |
| Server-controlled UI deceiving users (phishing inside a module) | A module can draw a fake login | Modules never receive credentials; login is only in the system browser; the shell chrome always shows module name, publisher and server in a non-spoofable frame |
| Side channels via notifications | Content shown from untrusted server | Plain text only, length caps, no HTML, no links except through `open_external` rules |
| Over-broad scopes | Token reused beyond intent | Scope per module, incremental consent, tokens never leave the core |
| Supply chain in the app itself | Same as any Rust/npm app | Section 6.1 supply-chain controls |

### 7.8 Effort for the module platform
- Manifest schema, signing tool, verification library, package installer (with hostile-archive tests): **L** (about 2–3 weeks).
- Module manager UI (install/update/uninstall, permission sheet and diff, activity log): **M**.
- Per-module webview isolation, custom scheme server, CSP, navigation lock, bridge with permission checks: **L** (about 2–3 weeks; depends on the multiwebview verification).
- Bridge plugin registry hook, `GET /modules`, package hosting, version negotiation: **M**.
- Optional registry (static signed index and client): **S–M**.
- WASM-component runtime for headless module logic: **L**, deferred.
- Platform total: about **8–11 weeks**, less if the first-party modules are built on it incrementally rather than first.

---

## 8. Security (cross-cutting)

### 8.1 Rules
- Defaults are the strict option. **No convenience fallbacks**: no plaintext token file, no unsigned package, no `http` AA server (outside the debug build), no "ignore certificate" switch, no copying secrets to the clipboard, no auto-fill of passwords, no token in a URL or log.
- Principle of least privilege between core, shell and modules. Rust code under `#![forbid(unsafe_code)]` except small, reviewed platform shims (hotkeys/overlay) with `undocumented_unsafe_blocks` lints on, as upstream already does (its Cargo lint set is a good starting point to reuse).
- Dependencies: minimal, audited, pinned.

### 8.2 CSP and Tauri configuration
- Shell and modules: strict CSP as in 7.6; no `unsafe-inline`; no remote scripts or fonts (bundle fonts, as upstream does); dev server origin only in debug builds.
- Tauri capabilities are per webview label and minimal. The shell can invoke the core's own commands; module webviews only `module_call`. Do not enable broad plugins (fs, shell, http, opener) for any webview. Use the Rust side for everything with a side effect.
- Navigation/webview creation controlled in Rust only.

### 8.3 Local secrets, Argon2id, app lock
- The only long-lived secret is the refresh token, in the keychain (2.3).
- **Optional app lock**: if enabled, a passphrase derives (Argon2id) a key that wraps the local cache key; the app requires it at launch and after idle. Parameters are stored with the data and **raised from the rocketencrypt minimum**: start at m = 64 MiB or more, t = 3, p = 1 and tune to about 0.5–1 s on Austin's slowest machine (OWASP's floor of 19 MiB / t=2 is the minimum, not the target); per-install random salt, passphrase minimum length enforced (no empty passphrase, the other rocketencrypt finding), memory zeroised after use, constant-time compares, failed-attempt delay.
- Any exported file (diagnostics, settings export) is encrypted with the same primitives (XChaCha20-Poly1305, fresh random nonce per message), never plaintext secrets, and never contains tokens.

### 8.4 YubiKey / WebAuthn friendliness
- Because login happens in the **system browser**, the app works with whatever AA offers. For hardware keys AA needs a WebAuthn or TOTP step on its login page (AA core has no WebAuthn by itself; a community Django WebAuthn add-on or a fronting SSO would be needed; **open question**).
- **Step-up**: for writes (group join/leave, any future approval action) the core re-runs authorization with `prompt=login` and a small `max_age`, then checks `auth_time` in the ID token. If the AA login page does not do MFA, step-up only proves password re-entry, and the doc should not claim more.
- No FIDO in-app implementation. The app does not handle passwords or authenticators at all.
- Signing keys (update/module signing) on hardware where tooling allows (8.5).

### 8.5 Lessons from the rocketencrypt review, applied
| Finding | Rule here |
|---|---|
| Decrypting a malicious file could write outside the chosen folder | Path sanitisation and canonicalise-then-contain on every write; extraction only after verification; no module-supplied paths anywhere (7.6 #6) |
| Private key stored as plain text | No plaintext secrets, keychain or session-only |
| Web UI could read/write the whole drive via broad fs scope | **No `fs` scope, no `**` globs, no filesystem API for modules**; native pickers return bytes, not paths |
| Accepted old, weaker formats | Single versioned formats; manifest `schema` accepted only for supported versions; no legacy parsers |
| Empty passphrase accepted | Passphrase minimum length wherever a passphrase exists |
| Argon2 at the bare minimum (19 MiB) | Argon2id with tuned, higher parameters, stored per record |

### 8.6 Logging and telemetry
No telemetry in v1. Local logs rotate, are redacted (tokens, auth codes, query strings of login URLs), and are readable only by the user. A "copy diagnostics" action excludes secrets by construction, with a unit test that scans output for token patterns.

---

## 9. Phased roadmap

Starts **after** the Rust migration (map server on AA login, per `MIGRATION-PLAN.md`; the desktop wormhole module depends on the token-exchange endpoint from that patch). Phase 0 can start earlier because it is paper plus AA-side work that does not touch the map server.

Estimates: S ≈ 1–3 days, M ≈ 3–7 days, L ≈ 1.5–3 weeks (one developer).

| Phase | Scope | Size | Depends on |
|---|---|---|---|
| **0. Foundations (AA side)** | `aa-desktop-bridge` skeleton, DOT public client with loopback redirect, custom scopes, discovery (signed), `me`, notifications read; test on COMP AA; extend OIDC claims (groups/state/corp/alliance) shared with the map patch | **M–L** | AA 5.5 on COMP |
| **1. Core shell + login** | Tauri 2 app, server picker, OIDC+PKCE in system browser, keychain, session-only fallback, notifications hub (polling), updater skeleton, CI builds for Windows/Linux (macOS best effort), signing set-up | **L** | Phase 0 |
| **2. Read-only modules** | Groups/services, timers, notifications UI, as plain first-party UI (before the sandbox) behind the same module interface; **tier 0 launcher** (menu-hook list, open in browser, deep links) | **M–L** (+ **S–M** launcher) | Phase 1 |
| **3. Module platform** | Manifest, signing tool, verifier, installer, per-module webviews, CSP, bridge, permission UI, activity log; convert phase-2 modules into packages | **L–XL** (8–11 weeks per 7.8, partly overlapping 2) | Phase 1, multiwebview check |
| **3b. Adapter layer, tier 1 (5A)** | Exposure model and admin approval page, denylist, fingerprinting, `report`/`check` commands, declarative engine and manifest validator, test kit and response scanner, generic viewer module (signed), first manifests for 2–3 simple apps (e.g. contacts, reporter) | **L–XL** (about 5–7 weeks) | Phase 0 (server side), Phase 3 (viewer packaged as a module) |
| **4. Wormhole module v1** | Supervised upstream sidecar, token exchange, small upstream patch for token input, server picker integration | **M** (+ **S** upstream patch) | Rust migration + AA provider patch |
| **5. Buyback and fleet modules** | Tier 2 Python adapters + endpoints + modules; write scopes only after review; scaffolder (dev-time) built here and used on the first adapters | **M + M** (+ **M–L** scaffolder) | Phases 3, 3b |
| **6. Wormhole module v2** | Headless crate extraction, Svelte UI, Tauri overlay, Wayland story | **L** | Phase 4 |
| **7. Hardening and release** | Authenticode (and macOS if wanted), external review of the module bridge and extraction code, hostile-archive and CSP tests, key ceremony, docs | **M–L** | Phases 3–6 |
| **8. Optional** | Registry, push gateway (SSE), WASM-component runtime, more tier 1/2 apps (contacts, wiki, reporter, selected corptools summaries), **tier 3 rendered-page view (only if tier 0/1 leave real gaps)**, signed adapter packs for sharing, Flatpak | **M–L each** | as needed |

Critical path: 0 -> 1 -> 3 -> 4; phase 3b runs beside 3 and 4 (the engine is server-side Python and independent of the sandbox work, only the viewer packaging waits for 3), and it is what delivers "any installed AA app is usable". A usable "login + notifications + groups + timers + wormhole sidecar" milestone lands around the end of phase 4, roughly **10–14 weeks** after the migration is done, with the module platform running in parallel after phase 1. Total including 3b and 5–7 is on the order of **6–8 months** part-time for one developer (the adapter layer adds roughly 5–7 weeks beyond the previous estimate, because tier 0 and part of the engine overlap other phases); treat it as a range, not a commitment. A cheaper cut if time is tight: ship tier 0 in phase 2, hand-build only the three tier 2 adapters, and postpone the declarative engine until a fourth app is actually wanted.

Each phase ends with: threat-model update, a negative-test list (what must fail), and a decision whether to continue.

---

## 10. Open questions

1. **Identity and policy**
   - Does the live AA enforce 2FA or WebAuthn on login? Needed to claim anything about YubiKey support and for step-up (8.4). Does Austin want a WebAuthn add-on installed on AA?
   - Which AA permission, group or state gates the app itself (e.g. an `access_desktop` permission)? One public client per AA instance, or per alliance on a shared AA?
   - Does AA 5.5.0's pinned DOT support the device flow, and what `ALLOWED_REDIRECT_URI_SCHEMES` is set today? (Loopback needs `http` allowed for that client.)
2. **Map server**
   - Token exchange vs accepting AA tokens directly (4.1)? Who owns that endpoint, and is it part of the upstream-friendly provider patch?
   - How should "Rust map access via AA group/state" map to modules visible in the app (same source of truth: one AA permission or two)?
3. **Wormhole module**
   - Phase 1 sidecar acceptable, with its separate tray and windows, or should the integration wait for the port? Is a small upstream PR (token via env/stdin/keychain) acceptable to Austin and likely to be accepted?
   - How important is the Wayland always-above-game overlay? (Upstream gets it from GPUI layer-shell; Tauri does not.)
   - Is the desktop app expected to **replace** upstream's desktop app for Austin's alliance, or live alongside it?
4. **Modules**
   - First third-party publisher: only Austin, or other alliance developers? That decides whether a registry, key rotation and a review process are needed in v1.
   - Is "unsigned local development of modules" needed? The plan says only in debug builds; is that workable for his developers?
   - Which timers app is in use, and is the buyback/AFAT upstream willing to accept an optional desktop hook (long-term cleaner than adapters)?
5. **Adapter layer (5A)**
   - Is **admin approval per exposure** (default deny, in the AA admin) acceptable, or does Austin want an "expose everything the user may see" switch? The design recommends against that switch; confirm.
   - Which apps beyond the first three matter, and which are staff-only (tier 0)? corptools in particular: keep it browser-only?
   - Licensing: the bridge imports adapted apps in-process. What license for the bridge (compatible with the MIT/GPL/AGPL plugins on his instance)? Needs a check per adapted app.
   - AI-assisted scaffolder: acceptable as a dev-time, offline, human-reviewed tool? Where does it run, and with what model/provider constraints?
   - Share adapter packs with other alliances (signed, still admin-approved), or keep them private?
   - Should an app's **row scope** ever be taken from its `Meta.permissions` alone for simple "all or nothing" apps (e.g. a shared list everyone with the permission may see)? The design allows `all_with_permission` only when the entity owner confirms in the approval step.
   - Do any installed apps change state on GET? (Decides whether tier 3 is even safe for them.)
   - Should the bridge's own admin show an audit view of what each user read through generic endpoints (privacy vs accountability)?
6. **Platform**
   - Windows signing route (certificate vs Azure Trusted Signing availability) and budget; macOS at all?
   - Linux targets: AppImage/deb only, or Flatpak (nicer for secrets and sandbox, harder for hotkeys/overlay)?
   - Tauri multiwebview status on the current release; if still unstable, accept window-per-module?
   - Name, license (MIT like upstream, or AGPL like many AA plugins) and where the code will live (repos are not created by this document).
7. **Operations**
   - Who holds the update key and module-signing keys, where is the offline backup, and what is the rotation drill? (Losing the update key strands installs.)
   - Push notifications: is polling enough, or is a small gateway wanted early?
   - Data retention: any local cache of AA data (groups, timers) allowed on disk, or memory only?

---

## Appendix A: Facts checked, and what is unverified

Checked in this task
- Upstream desktop: GPUI (`gpui-kit`), `cargo-packager`, `cargo-packager-updater` with compiled-in public key, `global-hotkey`, `arboard`, `tray-icon`, plaintext PAT in `desktop.toml`, unsigned binaries, MIT, version `0.1.0-alpha.10` (read from the local beta checkout).
- AA documentation lists Python-level developer APIs (Discord, django-esi, notifications, ...) and no general REST/ninja API.
- DOT docs: PKCE default-on, exact redirect matching with any-port loopback for `127.0.0.1`/`[::1]`, private-use schemes, custom scopes backend, device flow merged upstream (Nov 2025).

Not checked in this revision (section 5A): I did not inspect any installed AA app's source on Austin's instance, so the adapter triage is a proposal, and the statements about common AA app patterns (custom permissions, view-level row filtering, DataTables/AJAX pages, state-changing GET views) are general knowledge of Django/AA plugin conventions that must be confirmed per app before an adapter is written.

Not verified (do before committing to the design)
- Tauri 2 multiwebview stability, per-webview capability behaviour with custom schemes on Linux (WebKitGTK), and exact CSP injection behaviour with the isolation pattern.
- The version of DOT shipped with AA 5.5.0 and whether device flow is available.
- Whether aa-buybackprogram, AFAT, corptools expose any reusable service-layer functions suitable for adapters, and their current permission names.
- Windows signing options for Austin's situation.
- Actual map-server provider patch API (token exchange) since it is not written yet.
