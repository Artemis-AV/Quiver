# Working on Quiver

The maintainer reviews, merges and publishes. Claude proposes changes as pull requests and never merges or publishes.

## Changes

- Every change goes through a pull request, code and Markdown alike: work on a branch, push it, open a PR against `main`. Never push to `main`.
- Keep `README.md` current in the same PR when a change affects how the app is used or released.
- The guide (`docs`) is also the website's guide, artemis-av.com/guide: the website builds it from `main` each time the website deploys. The README links to the website's copy; links inside `docs` stay relative.
- In the PR description, say what changed in plain words and how it was tested.

## Names

- The app is Quiver, by Artemis AV (Artemis Audio Visual LLC). It was Overlay Studio before that, and Overlay Relay (an Electron app, repo `Artemis-AV/overlay-relay`) up to 1.2.0. Its bundle ID stays `com.artemis-av.overlay-relay`: installed copies only accept updates with the same ID, and macOS keeps permissions by it. A Mac copy that updated in place under an old name renames itself to `Quiver.app` (`app/src/main.rs`); the first launch copies the `Overlay Studio` data folder to `Quiver`, leaving the old one as it was (`crates/studio-engine/src/paths.rs`), or imports Overlay Relay's settings (`crates/studio-core/src/migrate.rs`). On Windows, the installer removes an Overlay Studio copy, keeping its settings (`app/windows/installer-hooks.nsh`).
- Release files are `Quiver-<version>-mac-arm64.zip` with `Quiver.app` inside, ad-hoc signed, with `CFBundleShortVersionString` equal to the release version, and `Quiver-<version>-windows-x64-setup.exe`, each with a `.sha256`. Every earlier updater (Overlay Relay 1.1 and 1.2, Overlay Studio 2.x) takes any file ending in `-mac-arm64.zip` and any `.app` inside, then checks the bundle ID, version and signature, so keep those endings and checks. The smoke test runs the 1.2.0 and 2.1.0 upgrades.

## Versions and releases

- Pull requests don't change version numbers. The version is picked when publishing: the maintainer's publish command offers the next fix, feature or big-change version (or the version in `app/Cargo.toml` when that's ahead of the latest release, as for 2.0.0), and the workflow writes it into the build.
- Releases are the maintainer's step, with a publish command kept outside this repo. It starts the **Build and release** workflow on `main` with its `publish` and `version` inputs, and the workflow builds, tests and publishes that version; installed copies then update themselves. Keep those inputs as they are, since the command depends on them.
- Never publish a release, create or push a tag, or start the workflow with **Publish** on. Merging to `main` only builds and tests.

## Testing

- `cargo test --release`: the engine (SRT and RTMP end to end, phone control, importing Overlay Relay's settings), SRT and RTMP interop, the reader (including a sweep of drawn scoreboards) and the scorebug. Needs `ffmpeg` and `srt-live-transmit` (`brew install ffmpeg srt`, or `apt install ffmpeg srt-tools`); tests skip what's missing. Current libsrt is stricter than older releases, so when SRT code changes, also test against a recent `srt-live-transmit` (`SRT_LIVE_TRANSMIT=/path/to/it`).
- Everything except `app/` builds and tests on Linux. The Mac code (`crates/studio-mac`, `app/`) only builds on a Mac; on Linux it can be type-checked with `cargo check --target aarch64-apple-darwin` using a std built from source (`-Zbuild-std`) and a stand-in C compiler.
- `scripts/smoke_test.py` checks the built app end to end on a Mac.
- Every PR builds and tests on a Mac in CI, with a real NDI receiver. Check that run before calling the PR ready.
