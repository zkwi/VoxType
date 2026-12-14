# VoxType maintenance guide

This document is for day-to-day maintenance and small release iterations. The goal is to help maintainers quickly decide which module a change belongs in, and which boundaries must not be casually crossed.

## Locate the path before you change code

VoxType's core path is:

```text
trigger recording -> microphone capture -> ASR provider -> optional LLM polish -> clipboard output -> stats and local history
```

Before editing, decide whether the change touches any of these areas:

- ASR provider, audio chunking, final-packet selection, empty-recognition handling.
- LLM trigger conditions, prompt assembly, recent context, or screen OCR reference text.
- Clipboard write, auto-paste, original-clipboard restore.
- Logs, diagnostic reports, statistics, local transcript history.
- Hotkeys, tray, window-close behavior.

If you touch these areas, read [ASR quality and latency guardrails](asr-quality-latency-guardrails.md) first, then decide the test scope.

## ASR provider boundaries

`src-tauri/src/asr_provider.rs` is the unified entry point. It is responsible for only three things:

- Resolve the current provider.
- Run start-up configuration gates.
- Hand recording-session parameters to the concrete provider.

Doubao protocol details live under `src-tauri/src/asr_ws/`. Alibaba Cloud FunASR protocol details live in `aliyun_asr.rs`. Do not push provider-specific WebSocket payloads, event parsing, or final-text selection logic back into `asr_provider.rs`.

The Doubao ASR directory is split by responsibility: `worker.rs` only orchestrates ASR, LLM, and output; `session.rs` handles the Doubao WebSocket session loop; `audio_stream.rs` handles the audio queue and send pacing; `connection.rs` handles connection tests and handshake; `final_text.rs` handles final-text selection; `partial_text.rs` handles live-caption throttling; `output.rs` handles final output events and side effects; `errors.rs` handles error classification. When adding Doubao behavior, put it in the matching module first — do not pile logic back into `mod.rs`.

When adding a provider, prefer the current lightweight dispatch style. Only introduce a trait or heavier abstraction once provider count and shared behavior are clearly duplicated.

## Final-text gates

Live captions and final text must be handled separately:

- Doubao: intermediate packets only update captions; final output waits for the final packet and second-pass sentence selection.
- Alibaba Cloud: `result-generated` only updates captions; final output must wait for `task-finished`.

No intermediate text may trigger LLM polish, paste, success stats, recent context, or automatic hotword history. An empty final text must enter the failure path.

## Settings page maintenance

The settings page should stay approachable for ordinary users, with advanced parameters available for repair:

- High-frequency, required fields are shown directly.
- Low-frequency, protocol, compatibility, or troubleshooting fields prefer a collapsed section.
- Advanced sections that are enabled, non-default, or have validation errors must auto-expand.
- Field-validation navigation is owned by `src/lib/utils/settingsFields.ts`; panel ids must match the component `id` values.
- Reuse `src/lib/components/common/AdvancedSettings.svelte` for collapsible panels — do not reimplement the same DOM/CSS on each page.
- Reuse `src/lib/components/common/ActionPanel.svelte` for "description + metadata + action buttons" cards; pages keep only business buttons and state checks.

When adding a settings field, follow the configuration-sync checklist in `AGENTS.md`. Do not change only Rust or only the frontend.

## Privacy and diagnostics

By default, never write any of the following into logs, diagnostic reports, release audits, or screenshots:

- Real credentials / API keys.
- Recognition transcript body.
- Hotwords, prompts, or recent-context body text.
- Screen OCR body text.
- Windows username paths.

Statistics store non-body metrics only. Even when recent context and automatic hotword history are enabled, they may only enter their own local data files — never write them back into `config.toml`.

## Clipboard and background cost

Clipboard I/O lives in `text_output.rs`. Saving settings updates the cache policy. Keep the following constraints intact.

- The clipboard must be opened with an owner window that belongs to the calling thread; do not fall back to `OpenClipboard(NULL)`. A NULL open can be taken over by any other program that also passes NULL, which surfaces as "Thread does not have a clipboard open" on the next read.
- Before reporting "some formats were not backed up", exclude formats that Windows re-synthesizes from a captured one. Otherwise every dictation reports a false warning whenever a screenshot is on the clipboard.
- Keep the same owner window for writing and readback. Allocate restoration buffers before opening the clipboard. Check the current content and restore within a single open operation on every retry.

Three native tests temporarily replace the system clipboard. Local test runs skip them by default. CI runs them serially on disposable GitHub-hosted Windows runners. For manual verification in an isolated environment, run the following command from `src-tauri` and check the output for any `skipped:` messages.

```powershell
cargo test --lib real_clipboard -- --ignored --nocapture --test-threads=1
```

VoxType lives in the tray, and a hidden WebView keeps running. When adding a timer, a poll, or a looping animation, make sure it stops while the window is hidden. To check background cost, look at the CPU-time delta of the app and its WebView processes; it should be close to zero when idle.

Check CPU time and context switches per thread. An idle main thread should show single-digit switches per second. Move the pointer over the tray icon, then move it away or close the overflow area and verify the main thread returns to idle. Tauri 2.13 brings in `tray-icon 0.27.0` with the [upstream timer fix](https://docs.rs/crate/tray-icon/0.27.0/source/src/platform_impl/windows/mod.rs). VoxType no longer starts a cleanup thread or stops timers by ID. The previous implementation is available in Git under `src-tauri/src/tray.rs` at `v0.23.1`.

Every log line carries a millisecond timestamp, so the time between two stages (for example "stop requested" to "paste shortcut sent") is the difference between two lines.

## Pre-release checks

Day-to-day changes:

```powershell
npm run test:unit
npm run ai:check
```

Before a release:

```powershell
npm run ai:release-check
npx tauri build
```

`ai:release-check` first confirms the debug EXE is not locked by a running VoxType instance, then covers the day-to-day checks, npm audit, Rust audit, clippy, and a Tauri debug build. It cannot cover real installation, the WebView2 bootstrapper, first launch, or uninstall; run the [installer smoke-test checklist](installer-smoke-test.md) on a clean virtual machine for those. If the preflight reports a file lock, close the debug app from this session and retry — do not wait until the final Tauri build to debug it. GitHub Actions CI reuses the same entry point; if local release checks fail, do not push a release branch.

Treat test evidence as three separate layers — do not mix them:

- Unit/governance tests use synthetic or local temporary data only and must not call providers.
- API-settings ASR connection tests use real credentials and send a program-generated short silence packet to the selected service, but do not open the microphone.
- Real recording regressions capture and send live microphone audio; only record them as completed when the change truly touches capture or the full ASR main path and a maintainer explicitly ran them.

Release version numbers should reflect impact:

- patch: pure maintenance, docs, small fixes, narrow copy changes.
- minor: user-visible features, clear UX adjustments, default-policy changes.
- major: breaking compatibility or requiring users to relearn the core workflow.

On release, keep `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`, `CHANGELOG.md`, `docs/audits/`, and the current release-audit entry in `docs/README.md` in sync.

The online GitHub Wiki is a separate git repository and is not updated by merges into the main repository, yet the setup guide the app opens on first launch is an online wiki page. After a release is merged, publish `docs/wiki/`; append `-- -DryRun` to preview the difference first. Wiki drafts must use absolute URLs when they reference other files in the repository: relative links stop working once published, and the governance check rejects them:

```powershell
npm run wiki:publish
```

## Configuration sync, secrets scan, and rollback

Before merging maintainer changes that touch settings or release metadata:

```powershell
npm run check:governance
npm run scan:secrets
```

`check:governance` validates docs/governance consistency used by CI. `scan:secrets` must stay clean — never commit transcripts, credentials, hotwords, prompts, OCR text, recent context, logs, statistics dumps, or Windows username paths.

If a release build or publish is bad:

1. Stop distributing the bad artifact (GitHub Release / installer channel).
2. Prefer a forward fix release over rewriting published tags.
3. Record the incident under `docs/audits/` and link it from `docs/README.md`.
4. Re-run `npm run ai:release-check` on the fix branch before tagging again.

Chinese original: [maintenance-guide.md](maintenance-guide.md).