# Releasing

1. Set the new version in three places: `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`.
2. Run the checks from the README and click through the app in both languages. Write the release notes in `docs/release-notes/vX.Y.Z.md`, English then Ukrainian; without that file the draft gets GitHub's list of commits.
3. Commit, then push a tag: `git tag v0.1.0` and `git push origin v0.1.0`.
4. The `release` workflow builds the exe twice under two names, each with its SHA-256, and opens a **draft** release:
   - `CHYSTO-v0.1.0-portable.exe`: the versioned file, for people browsing the releases;
   - `CHYSTO-portable.exe`: the same file under a name that never changes.
5. Read the draft, then publish it by hand. Only a published release that is not marked as a pre-release becomes "latest".

## The download link

The landing page (`chysto-tweaks/landing`) links to

```
https://github.com/chysto-tweaks/chysto/releases/latest/download/CHYSTO-portable.exe
```

GitHub sends that address to the file of the newest published release, so the page never needs a change for a new version. While this repository is private, the link works only for people signed in to GitHub with access to it; for everyone else it gives 404.

## Not done yet

- **Code signing.** The exe is unsigned, so SmartScreen warns on first run. The plan: SignPath Foundation, free for open-source projects. It accepts only a public repository whose program is already released, so the first release goes out unsigned and the application follows. Azure Artifact Signing takes individual developers from the USA and Canada only. The signing step goes between the build and the upload in `.github/workflows/release.yml`.