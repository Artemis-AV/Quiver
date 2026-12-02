# Working on Overlay Studio

Elijah reviews, merges and publishes. Claude proposes changes as pull requests and never merges or publishes.

## Changes

- Every change goes through a pull request, code and Markdown alike: work on a branch, push it, open a PR against `main`. Never push to `main`.
- Keep `README.md` current in the same PR when a change affects how the app is used or released.
- In the PR description, say what changed in plain words and how it was tested.

## Names

- The app was called Overlay Relay up to 1.1.0 (repo `Artemis-AV/overlay-relay`) and was an Electron app up to 1.2.0. Its bundle ID stays `com.artemis-av.overlay-relay`: installed copies only accept updates with the same ID, and macOS keeps permissions by it. A copy that updated in place under the old name renames itself (`app/src/main.rs`), and the first launch imports Overlay Relay's settings (`crates/studio-core/src/migrate.rs`).
- Release zips must stay named `Overlay-Studio-<version>-mac-arm64.zip` with `Overlay Studio.app` inside, ad-hoc signed, with `CFBundleShortVersionString` equal to the release version: older copies' updaters check all of that.

## Versions and releases

- Pull requests don't change version numbers. The version is picked when publishing: Elijah's `Publish Release.command` offers the next fix, feature or big-change version (or the version in `app/Cargo.toml` when that's ahead of the latest release, as for 2.0.0), and the workflow writes it into the build.
- Releases are Elijah's step. He runs `Publish Release.command`, which he keeps in `~/Developer/Overlay Studio` on his Mac; it isn't in this repo. It starts the **Build and release** workflow on `main` with its `publish` and `version` inputs, and the workflow builds, tests and publishes that version; installed copies then update themselves. Keep those inputs as they are, since changing them means changing his copy of the command too.
- Never publish a release, create or push a tag, or start the workflow with **Publish** on. Merging to `main` only builds and tests.

## Testing

- `cargo test --release`: the engine (SRT and RTMP end to end, phone control, importing Overlay Relay's settings), SRT and RTMP interop, the reader (including a sweep of drawn scoreboards) and the scorebug. Needs `ffmpeg` and `srt-live-transmit` (`brew install ffmpeg srt`, or `apt install ffmpeg srt-tools`); tests skip what's missing. Current libsrt is stricter than older releases, so when SRT code changes, also test against a recent `srt-live-transmit` (`SRT_LIVE_TRANSMIT=/path/to/it`).
- Everything except `app/` builds and tests on Linux. The Mac code (`crates/studio-mac`, `app/`) only builds on a Mac; on Linux it can be type-checked with `cargo check --target aarch64-apple-darwin` using a std built from source (`-Zbuild-std`) and a stand-in C compiler.
- `scripts/smoke_test.py` checks the built app end to end on a Mac.
- Every PR builds and tests on a Mac in CI, with a real NDI receiver. Check that run before calling the PR ready.
