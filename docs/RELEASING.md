# Releasing

1. Set the new version in three places: `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`.
2. Run the checks from the README and click through the app in both languages.
3. Commit, then push a tag: `git tag v0.1.0` and `git push origin v0.1.0`.
4. The `release` workflow builds `CHYSTO-v0.1.0-portable.exe` with its SHA-256 and opens a **draft** release. Read it, then publish it by hand.

## Not done yet

- **Code signing.** The exe is unsigned, so SmartScreen warns on first run. Options for an open-source project: SignPath Foundation (free, by application) or Azure Trusted Signing (paid). The signing step goes between the build and the upload in `.github/workflows/release.yml`.
- **Administrator manifest.** Real writes to `HKLM` and services need elevation. It is added together with real writes, through `tauri_build::WindowsAttributes::app_manifest` in `src-tauri/build.rs`. Trial mode does not need it.
- **LICENSE file.** The manifests say GPL-3.0-or-later; add the licence text itself when the repository is created (GitHub offers it in "Add a license").
- **Ko-fi link.** The Support button shows a notice until there is a page to open.