# Releasing AA Desktop

The desktop app version is `0.3.1`. The same number is in `desktop/src-tauri/tauri.conf.json`, `desktop/src-tauri/Cargo.toml`, and `desktop/package.json`. A release tag is `v` plus that version (`v0.3.1`). The bridge package in `bridge/pyproject.toml` stays `0.3.0` (`bridge-v0.3.0`) until the bridge itself changes.

`.github/workflows/release.yml` runs on `v*` tags. It builds the Windows NSIS installer, the Linux AppImage and `.deb`, and the macOS app and `.dmg`, signs the updater files, writes `latest.json`, and publishes a GitHub Release on this repository. Installed copies look for:

`https://github.com/Thrainkrilleve/aa-desktop/releases/latest/download/latest.json`

The bridge package is a different release. `.github/workflows/publish.yml` publishes it on `bridge-v*` tags. See [pypi.md](pypi.md).

## One-time signing key

Generate the minisign key on your own computer. Do not commit it, and do not paste the private key into the repository:

```bash
cd desktop
npm run tauri signer generate -w ~/.tauri/aa-desktop-updates.key
```

The `.key.pub` file is the public key. Put it in one of these places:

- `plugins.updater.pubkey` in `desktop/src-tauri/tauri.conf.json`, or
- the `AA_DESKTOP_UPDATER_PUBKEY` variable on the `release` environment. The workflow copies that into the release build.

Paste the `.pub` file as `tauri signer generate` wrote it. That file is one base64 line (`dW50cnVzdGVkIGNvbW1lbnQ6…`). Decoded, it is `untrusted comment: minisign public key…` and a line starting with `RW`. Tauri expects the base64 line, not the decoded text. A raw minisign key is accepted as well.

An empty pubkey is valid for local compiles and for CI. Those builds do not check for updates. A `v*` release refuses to run until the public key and the private key are both set.

On the `release` environment (Settings → Environments):

- Required reviewer: you. The run waits for approval before it signs or publishes.
- Deployment tags: `v*`.
- Secret `TAURI_SIGNING_PRIVATE_KEY`: the contents of `aa-desktop-updates.key`.
- Secret `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: the key's password, if it has one. Leave it unset when the key has no password.
- Variable `AA_DESKTOP_UPDATER_PUBKEY`: the public key, when it is not already in `tauri.conf.json`.
- Variable `AA_DESKTOP_UPDATER_PUBKEY_NEXT`: optional second public key, for rotation. The app tries the current key, then this one. Both checks are minisign. There is no unsigned fallback.

## Tag a release

1. Set the release version (this release is `0.3.1`) in the three files above, and refresh `desktop/Cargo.lock` and `desktop/package-lock.json` so they match. Bump `bridge/pyproject.toml` only when the bridge itself changes. It is still `0.3.0`.
2. Add a `## [X.Y.Z]` section to `CHANGELOG.md` for that version. The release workflow copies it into the GitHub Release and into `latest.json` notes, which the in-app updater shows. If the section is missing, the annotated tag message is used instead. Merge that to `main`.
3. Tag and push:

```bash
git tag -a v0.3.1 -m "Release notes for this version."
git push origin v0.3.1
```

4. Approve the `release` environment run.

The workflow checks that the tag matches the version, builds the installers, and fails if an updater file has no `.sig`. `latest.json` and the installers are attached to the GitHub Release for that tag. The app downloads an update only after someone clicks **Update & Restart**, and only when the signature matches the compiled public key.
