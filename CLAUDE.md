# Working on Overlay Studio

Elijah reviews, merges and publishes. Claude proposes changes as pull requests and never merges or publishes.

## Changes

- Every change goes through a pull request, code and Markdown alike: work on a branch, push it, open a PR against `main`. Never push to `main`.
- Keep `README.md` current in the same PR when a change affects how the app is used or released.
- In the PR description, say what changed in plain words, how it was tested, and whether the PR raises the version.

## Names

- The app was called Overlay Relay up to 1.1.0 (repo `Artemis-AV/overlay-relay`). Its bundle ID stays `com.artemis-av.overlay-relay`: installed copies only accept updates with the same ID, and macOS keeps permissions by it. `src/rename.js` moves an updated copy to the new name.

## Versions and releases

- A PR that changes the app raises `version` in `package.json`: patch for fixes, minor for new features. Skip that when `main` already carries a version that has no release yet. PRs that only change docs or tests leave the version alone.
- Releases are Elijah's step. He runs `Publish Release.command`, which asks the **Build and release** workflow to build, test and publish the version in `package.json` on `main`; installed copies then update themselves.
- Never publish a release, create or push a tag, or start the workflow with **Publish** on. Merging to `main` only builds and tests.

## Testing

- `npm test`: RTMP, SRT, scoreboard and publisher tests. Needs `ffmpeg` and an SRT receiver: ffmpeg built with libsrt, or `srt-live-transmit` (`brew install srt`, or `apt install srt-tools`). Current libsrt is stricter than older releases, so when SRT code changes, also test against a recent `srt-live-transmit` (`SRT_RECEIVER=srt-live-transmit SRT_LIVE_TRANSMIT=/path/to/it`).
- `SMOKE_DEV=1 xvfb-run -a node scripts/smoke-test.js` on Linux runs the end-to-end checks without packaging (NDI is skipped without a runtime).
- Every PR also builds and tests on a Mac in CI, with a real NDI receiver. Check that run before calling the PR ready.
