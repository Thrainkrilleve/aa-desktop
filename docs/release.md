# Releasing AA Desktop

A release is a `v*` tag. `.github/workflows/release.yml` builds the installers on Windows, Linux and macOS, signs the update files, and publishes them with `latest.json` on this repository's GitHub Releases. The short setup is [releasing.md](releasing.md). The bridge package is published separately by `publish.yml` on `bridge-v*` tags.

Installed copies check `latest.json` shortly after start and every six hours. When a newer version is listed, the app shows it with its notes. It installs only after the user clicks **Install and restart**, and only if the download's signature matches a public key compiled into the app. Older versions are never installed over newer ones.

## One-time setup

### 1. The update signing key (offline, by the owner)

The updater uses minisign keys. Generate the key on your own computer, not in CI, and never commit it:

```bash
cd desktop
npx tauri signer generate -w ~/.tauri/aa-desktop-updates-1.key
```

- Choose a strong password. The private key file is encrypted with it.
- Back up the `.key` file and its password somewhere safe and offline. **If the key is lost, installed apps can never update again**; users would have to reinstall by hand. The same is true if it leaks: anyone with it can ship an update.
- The `.key.pub` file is the public key. It is not secret.

For rotation, generate a second key (`aa-desktop-updates-2.key`) now or later. The app accepts an update signed by either the current key or the "next" key. To rotate:
1. Ship a release that has the new public key as `AA_DESKTOP_UPDATER_PUBKEY_NEXT`, still signed with the old key.
2. Once most installs have it, sign with the new key, and make it `AA_DESKTOP_UPDATER_PUBKEY`.

### 2. The `release` environment in this repository

Settings → Environments → New environment `release`:

- **Required reviewers:** yourself. Every release run waits for your approval before anything is signed or published.
- **Deployment branches and tags:** "Selected", with the tag pattern `v*`.
- **Secrets:**
  - `TAURI_SIGNING_PRIVATE_KEY`: the contents of `aa-desktop-updates-1.key`.
  - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: its password, when the key has one.
- **Variables:**
  - `AA_DESKTOP_UPDATER_PUBKEY`: the contents of `aa-desktop-updates-1.key.pub`, when that public key is not already in `tauri.conf.json`.
  - `AA_DESKTOP_UPDATER_PUBKEY_NEXT`: optional, the next key's `.pub`.
  - `WINDOWS_SIGN_COMMAND`: leave unset for now (see Code signing).

The update manifest is always `https://github.com/Thrainkrilleve/aa-desktop/releases/latest/download/latest.json`. Builds made anywhere else (local, normal CI) have no public key compiled in, so they never update themselves.

## Making a release

1. Set the version in `desktop/src-tauri/tauri.conf.json`, `desktop/src-tauri/Cargo.toml`, and `desktop/package.json`, and refresh the lockfiles. Merge that to `main`.
2. Tag it with the release notes as the tag message:

   ```bash
   git tag -a v0.2.0 -m "Automatic Gamelog upload to Pilot Stats, tray mode, and in-app updates."
   git push origin v0.2.0
   ```

3. Approve the run when GitHub asks (the `release` environment).
4. The run builds:
   - Windows: NSIS installer, per-user, no admin prompt.
   - Linux: AppImage and `.deb`.
   - macOS: app and `.dmg`, unsigned, best effort.

   It checks that the tag matches the version, then publishes the release with `latest.json` and `SHA256SUMS`.

Pilots download the Windows installer from this repository's Releases the first time; later versions arrive through the app.

## Code signing (Windows)

The first test round is **unsigned**: Windows SmartScreen shows "Windows protected your PC", and testers choose "More info → Run anyway". The updater signature is separate and is always on.

To add Authenticode later, set `WINDOWS_SIGN_COMMAND` on the `release` environment to a command Tauri runs on each binary, with `%1` standing for the file. For example, with Azure Trusted Signing's `trusted-signing-cli` or `signtool` and a certificate in the runner. Tauri signs the executables and the installer with it, before the updater signature is made. A certificate on a hardware token can't be used from a GitHub runner; signing then moves to the owner's machine.

## What the app accepts

| Check | Where |
| --- | --- |
| Manifest over https only | `desktop/src-tauri/src/updates.rs` (the GitHub Releases URL is https, and `http` is refused) |
| Signature against the current key, then the next key | `updates.rs`, `install` |
| No downgrades | updater plugin default (`allowDowngrades` false) |
| Install only after the user clicks | shell banner; `update_install` is the only install path |
| No updater commands for the window | `capabilities/main.json` grants none of the plugin's commands; `shell_config.rs` test |
