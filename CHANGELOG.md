# Changelog

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versions here match the desktop app in `desktop/src-tauri/tauri.conf.json`.

## [Unreleased]

## [0.8.1] - 2026-12-01

### Fixed

- Local & D-Scan Paste reads the clipboard in the app, so it works when the webview cannot. Analyze reads the text in the box, and a failed Paste, Analyze, or clipboard watch shows the error instead of doing nothing.

### Added

- Settings → Debug keeps a local log (level, seven days, size cap) and a live viewer. Open log folder, copy diagnostics, and export a debug bundle. The bundle redacts secrets, tokens, emails, and character ids. Self-tests report pass or fail with the error. An error toast can open the matching log line, and a performance overlay can be turned on for the map. Nothing is uploaded.
- Focus on the map centers and zooms on that character's system, with a screen-space chip (name and portrait) and follow mode. Other online alts are smaller chips. A character with no system shows "Location unknown" and no jump ring. The jump ring, when shown, is centered on that system and labeled.
- Online Alts lists only characters with a log update in the last 20 minutes. Older characters sit in a collapsed Offline section, without jump or hostile distance. A listener header that is not a character name, such as "info", is ignored.

## [0.8.0] - 2026-11-30

### Changed

- The shell uses one dark token set, a bundled Inter font, a flush icon sidebar, a top bar with Ctrl+K, mute, and an alert count, and a compact status bar. Overview is a full-width grid of characters, system status, stat tiles, live intel, and recent sessions. The inspector stays closed until a row is selected. Tokens and layout are described in `docs/design/README.md`.

## [0.7.1] - 2026-11-30

### Fixed

- A self jump such as `(None) Jumping from Hirtamon to Ansila`, and Local `Channel changed` lines, only move the active character. They are not intel. The clock in a log timestamp is not a hostile count.
- Logs already on disk when the watcher starts are history. Only lines appended after a file is first seen, and dated within two minutes, can alert.
- The map no longer rebuilds every system on a timer. Intel snapshots are sent only when alts or the ticker change, and a frame is painted once per change.
- Pasted Local lists and D-scans accept Windows line endings, non-breaking spaces, a missing type id, and distances like `1,234 km`, `12 AU`, and `-`.
- An alt with no known system shows Unknown, not Safe. Distance from you and distance to a hostile are separate. The active character is marked.

### Added

- Mute, in the telemetry bar and the tray, and a 15, 30, or 60 minute mute, are saved on this computer. Alert sounds are generated tones, or a wav, mp3, or ogg copied into app data, with a volume slider and a preview in Settings. Capital and cyno can use a different tone from other alerts.
- The close button quits. "Close button minimizes to the tray" is optional, and the first hide explains that Quit is in the tray menu. Tray Quit always exits, including the fly HUD.

## [0.7.0] - 2026-11-30

### Added

- The New Eden map draws on WebGL when the machine has it, and on the 2D canvas otherwise. Zoom eases toward the cursor and the labels stay readable.
- Region schematic lays a region's systems out as boxed cards with gate lines, Ansiblex dashes, and cross-region exits.
- Map overlays color systems by security, ship, pod, or NPC kills, jumps per hour, or sovereignty. Hostile hits within 15 minutes draw a trail, and a jump-range ring uses real light-year coordinates.
- The map toolbar floats over the chart. Hover shows a system tooltip, right-click sets a route or opens zKillboard and DOTLAN, and Ctrl+K jumps to a system.

## [0.6.0] - 2026-11-30

### Added

- The New Eden map canvas follows the window size and the display scale, so gates, route glow, and system names stay sharp when the window is resized or the screen is HiDPI.
- Local & D-Scan accepts a paste or Ctrl+V, and an optional clipboard watch that stays off until you turn it on. A D-scan is grouped by ship class with on-grid and off-grid counts. A local list is grouped by corporation or alliance from public ESI, with a hostile badge when intel names that group and a zKillboard link opened in the system browser.
- An optional Fly HUD strip stays above other windows and shows the active alt, security, nearest hostile, and the next planned jump. Closing the main window closes the strip.

## [0.5.1] - 2026-11-30

### Fixed

- The New Eden map opens fitted to every system and the wheel zooms in as well as out. Region names show while zoomed out, and system names appear as you move in.

### Added

- Sync from ESI asks the Alliance Auth bridge for Ansiblex jump gates on the signed-in account and keeps pasted bridges. The bridge is 0.3.1. A missing EVE token scope is named instead of failing silently.

## [0.5.0] - 2026-11-30

### Added

- The New Eden map pans and zooms, names systems as you move in, and a click shows security, jumps from online alts, and recent intel.
- An inline route planner offers shortest, safer, and avoid-hostile paths. Ansiblex bridges you paste in are drawn and used as jumps.
- An optional zKill activity layer reads public ESI kill counts, and an optional wormhole-chain URL can add those jumps when you turn it on.

## [0.4.3] - 2026-11-30

### Fixed

- Intel & Map opens when several alts report the same intel line in one second. Those copies are one ticker row and one alert, and the list keys cannot collide.

## [0.4.2] - 2026-11-30

### Fixed

- Intel & Map opens from the sidebar even when no Alliance Auth server is signed in, and the workspace scrolls to that view.
- A refresh token already in the OS keychain restores the session after launch. A first look that misses the token or runs before the network is up does not stick, and the window loads server info when the restore finishes.

## [0.4.1] - 2026-11-29

### Fixed

- Intel lines with bullets, em dashes, or other multi-byte characters no longer crash the watcher when the detail is shortened.
- A fault in the intel watcher no longer poisons its lock or aborts the app. The next scan continues.

## [0.4.0] - 2026-11-29

### Added

- Rust watcher for EVE Chatlogs and Gamelogs, including UTF-16LE logs and files that shrink when a session rotates.
- Online alt tracking from local chat, with real CCP character portraits cached on disk.
- Bundled New Eden jump graph for k-space and Pochven (5,431 systems) so jump counts stay on the machine.
- Jump-distance intel alerts for hostiles, capitals, and cynos. Test Alert stays in Settings.
- Hybrid Command Deck layout: obsidian shell, Intel & Map, online-alt roster, and watcher health on the telemetry bar.

## [0.3.2] - 2026-11-29

### Fixed

- Refresh tokens are stored as chunked UTF-8 secrets, so Windows Credential Manager's 2560-byte UTF-16 limit no longer drops a sign-in when the app quits.
- Startup restores every saved server and refreshes it silently. A network blip keeps the saved token instead of signing the server out.
- A rotated refresh token is written before the ID token or account check can fail, so the next launch still has a usable sign-in.

## [0.3.1] - 2026-11-29

### Added

- The telemetry bar shows the app version on the right. An available update is marked beside it, and clicking the version opens Settings.

## [0.3.0] - 2026-11-29

### Added

- `GET /me` reports staff, superuser, Core groups, and the signed-in user's securegroups memberships when that app is installed.
- Discovery returns `site_name` so Add Server can name the server from the site.
- Add Server asks only for the Auth URL, then opens the browser to sign in. The server is kept after a successful sign-in.
- A prompt when the signed-in account has no main character or looks like a Guest alt, with a way to sign in again or continue.
- Command Deck Auth Apps come from the launcher links the account can see. Admin opens only for staff and superusers. Native Pilot Stats appears only when `/modules` lists it.
- GitHub Releases and the in-app updater take their notes from this changelog.
- Orbital Crest icon set for the Windows, Linux, and macOS bundles, also shown in the Command Deck sidebar.

## [0.2.0] - 2026-11-29

### Added

- Command Deck shell: server rail, module rail, inspector, and telemetry.
- Native Pilot Stats views, uploads, settings, and parser-version re-upload.
- Signed Tauri updater. Installers and `latest.json` publish from `v*` tags.
- PyPI publishing for `aa-desktop-bridge` on `bridge-v*` tags.

## [0.1.0] - 2026-11-28

### Added

- Initial Alliance Auth desktop bridge and Tauri app.
- Browser OIDC sign-in, server profiles, and the Gamelog watcher.
