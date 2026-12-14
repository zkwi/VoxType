# VoxType voice typing guide · Shortcuts, hotwords, and automatic paste

Press `Ctrl + Q` once to start dictating and again to stop. If names or technical terms come out wrong, add them as [hotwords](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Setup-Guide-English.md#hotwords). If text takes too long to appear, try a recording with AI editing off and compare the wait.

[Change recording shortcuts](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Feature-Guide-English.md#3-global-triggers) · [Restore the clipboard](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Feature-Guide-English.md#6-auto-paste-and-clipboard-restore) · [Reduce latency](https://github.com/zkwi/VoxType/blob/main/docs/wiki/Feature-Guide-English.md#15-latency-optimization) · [简体中文](https://github.com/zkwi/VoxType/wiki/Feature-Guide)

## 1. Core Workflow

```text
Trigger recording → Capture microphone audio → Selected ASR service → Optional LLM polishing → Write clipboard → Auto paste → Restore clipboard → Stats and logs
```

Main workflow guarantees:

- Empty recognition becomes a failure and does not trigger polishing, paste, or successful statistics.
- The UI only shows "polishing" when LLM polishing is enabled, polishing length reaches `min_chars`, and Base URL, API Key, and model are complete.
- Floating captions show real-time text, elapsed state, and errors only.
- Usage statistics do not store recognized text.

## 2. Home

The Home page is for daily use:

- Check current input state.
- Start or stop recording.
- Open the main shortcut, backup trigger, or microphone settings from their status controls. The idle settings summary links to recognition, polishing, vocabulary, and paste settings.
- See the 24-hour and 7-day activity, input speed, estimated time saved, and all-time local totals. Choose **View usage details** to open Analytics.
- After a successful input, temporarily view, copy, or immediately clear the latest recognized text in the current window. It is not written into usage stats, logs, or diagnostic reports, and is cleared when the window is hidden, the app exits, or a new recording starts.
- If clipboard writing or automatic pasting fails, Home displays a **Temporary recovery text** fallback card in session memory only (never written to logs, stats, or disk), allowing you to retry **Copy text**, expand and copy manually, or **Clear** it; it also clears automatically on the next recording, next successful output, interruption, or next non-output error.
- The main window shows only the latest error notice. Its originating recording counts toward a five-session window, a newer error restarts the count, and the notice clears when the sixth session starts or when closed manually.

## 3. Global Triggers

Default trigger: `Ctrl + Q`.

Use General & Shortcuts to turn the main shortcut off. Backup triggers pause during shortcut capture and resume when it ends. Press Esc or move focus to keep the previous combination.

| Trigger | Default | Recommendation |
| --- | --- | --- |
| Main shortcut | On | Keep it on |
| Middle mouse | Off | Enable only after checking browser/editor conflicts |
| Right Alt | Off | Can conflict with IMEs or shortcuts |
| Right Ctrl | Off | Release Right Ctrl to start or stop recording when enabled |

Extra triggers (Right Alt, Right Ctrl, and Middle mouse) are all off by default with no low-level keyboard or mouse hooks installed. Hooks are installed on demand only while an extra trigger is enabled, and VoxType takes over that key (for example, while Right Ctrl is enabled, Right Ctrl shortcuts stop working in other apps while Left Ctrl works as usual). The main shortcut ignores OS key-repeat while held down so holding it does not immediately stop recording.

Avoid enabling multiple easy-to-misfire triggers unless you really need them.

## 4. Microphone Capture

VoxType uses Rust `cpal` to capture PCM audio.

Defaults. These are low-level parameters, so most users do not need to change them in the settings UI; edit `config.toml` only when troubleshooting:

- Sample rate: `16000`
- Channels: `1`
- Segment size: `200ms`
- Max recording duration: `300s`
- ASR no-feedback auto-stop: `30s` by default, `0` disables it
- Microphone input gain: `0 dB`

VoxType normalizes the actual microphone input to `16000Hz`, mono, 16-bit PCM before sending it to the selected ASR service. `sample_rate` and `channels` are capture preferences, not the final wire format.

Tips:

- Select a fixed input device if you have multiple microphones. Use Refresh devices after connecting one to update the list and setup status.
- Low volume, long distance, noisy rooms, and disabled Windows microphone permission can cause empty recognition.
- If the microphone is quiet but clear, check the system microphone level and distance first; if the recording quality card still repeatedly reports low volume, raise input gain slightly in recording troubleshooting to `+3 dB` or `+6 dB`.
- A microphone input-stream error fails the current session immediately, so incomplete audio is not polished, pasted, or counted as success.
- If the microphone fails to start, the floating caption shows a troubleshooting message for about 1.8 seconds. General & Shortcuts → Microphone includes an off-by-default switch for muting system audio during recording.
- ASR no-feedback auto-stop defaults to 30 seconds. If the provider returns no effective text feedback for that window, VoxType stops through the normal grace flow and does not depend on local volume thresholds.
- System-volume mute while recording is off by default; enable it only if echo affects recognition.

## 5. ASR Service

VoxType uses Doubao `bigmodel_async` WebSocket by default, and Alibaba Cloud FunASR can be selected from Speech & Polishing. Doubao can use a speech console API Key, the legacy App Key + Access Key flow, or a dedicated Volcengine Ark Agent Plan API Key. Each credential set is stored locally, while Agent Plan automatically uses its fixed endpoint and Doubao Streaming ASR 2.0 Resource ID. Both ASR providers share the same recording, caption, final text, LLM, clipboard, and stats workflow.

Doubao mode keeps two-pass recognition enabled by default. Live captions are feedback only, while pasted output waits for Doubao's final package, prefers final `definite=true` utterances (deduplicating heavily overlapping segments), and can use a highly overlapping final full text to recover missing head or tail words. After the first final packet, only another final packet can revise the result. Duplicate confirmations do not extend the wait. Captions skip interim revisions withdrawn before the next refresh.

Alibaba Cloud FunASR mode waits for `task-finished` and uses only final sentences. A `task-failed` event ends the session immediately and reports the error category. VoxType sends `finish-task` right after the final audio packet. For both providers, error logs keep service codes or known categories and omit the provider's free-form error text. If the connection closes early or the final wait times out, VoxType fails the session instead of pasting interim text. In Doubao mode, the main workflow forces two-pass recognition, utterance output, and `full` cumulative result delivery. First-word acceleration is disabled by default to prioritize beginning-word accuracy, while DDC semantic smoothing is enabled by default for light ASR-side smoothing on short and medium text.

A `700ms` accidental-press guard applies right after stopping recording so a quick double press does not discard the dictation. After that `700ms` window, pressing any enabled input trigger while waiting for the final result interrupts the old session and immediately starts a new recording; a late result from the interrupted session cannot continue to polishing, paste, or stats.

As soon as LLM polishing starts (without waiting for the `450ms` caption delay), press an enabled trigger again to abort polishing immediately and output the original final transcript.

Quality and latency factors:

| Factor | Recommendation |
| --- | --- |
| Audio segment | Keep the internal default 200ms |
| Microphone input gain | Default 0 dB; quiet but clear mics can try a small +3 dB or +6 dB boost |
| Server endpointing | `end_window_size` defaults to 800ms; existing manual config is preserved |
| First-word return | `enable_accelerate_text` defaults to off with `accelerate_score = 0`; enable it manually only when faster live-caption startup matters more |
| Semantic smoothing | `enable_ddc` is on by default; disable it manually when exact proper nouns, short commands, paths, or punctuation-sensitive dictation matter more |
| Result type | The main workflow forces `full` so the final package contains the complete cumulative text; interim captions are feedback only |
| ASR no-feedback fallback | Defaults to 30 seconds; set `no_feedback_auto_stop_seconds = 0` to disable |
| Final result timeout | Default 15s; adjust in `config.toml` only for network/service issues |
| Hotwords | Important for proper nouns and product names |
| Recent context | Useful for continuous writing, but disabled by default for privacy; when enabled, it is sent to the selected ASR service |
| Screen context | On by default; captures the current display once and sends a compressed screenshot directly to AI polishing (with OCR fallback for text-only models) while Windows OCR still assists speech recognition; switchable to OCR text only |

## 6. Auto Paste and Clipboard Restore

After recognition, VoxType:

1. Writes the final text to the clipboard.
2. Sends `Ctrl+V` or `Shift+Insert`.
3. Tries to restore the previous clipboard.

General & Shortcuts exposes:

- `Ctrl+V`: default and suitable for most text fields.
- `Shift+Insert`: useful for apps that intercept `Ctrl+V`.
- Clipboard only: useful when you do not want VoxType to send paste keys.
- Clipboard restoration is on by default. VoxType reads back the text while writing it to reduce contention with sync tools. It checks the sequence under the restore lock and compares text if the sequence changed or is unavailable. A change between `\r\n` and `\n` alone still allows restoration. New content and content that cannot be verified stay on the clipboard.
- Snapshot caching and time budget: during consecutive dictations, if the clipboard sequence number has not changed, VoxType reuses a short-lived in-memory snapshot (automatically released after 5 minutes, `16 MiB` cap, cleared immediately on sequence mismatch, disabling restore, clipboard-only mode, or manual copy). Single-format overflows skip only that format so smaller formats are still preserved, and snapshot capture uses a `180ms` time budget to prevent large delayed-render formats from stalling paste.
- Recovery fallback on write failure: if writing to the clipboard or pasting fails (for example, while another app or the lock screen holds the clipboard lock), Home keeps a **Temporary recovery text** card in session memory only (never logged or saved to disk) for one-click retry copy or manual selection, and clears it automatically on the next recording or successful output.

Low-level clipboard restore delay, snapshot size, and retry parameters stay in `config.toml`.

If paste fails but text was copied, press `Ctrl + V` manually. If clipboard writing itself failed, open Home and use the **Temporary recovery text** card to retry copying or copy it manually.

## 7. LLM Polishing

LLM polishing is useful for:

- Cleaning dictated long sentences.
- Removing filler words and repetition.
- Structuring long text into paragraphs or bullet-like lines.
- Preserving proper nouns with hotwords and scene notes.

Defaults:

- ASR only unless LLM polishing is enabled.
- Text below `min_chars` is not polished. CJK characters count individually, while English and numbers count by contiguous word-like segments.
- Thinking is disabled with provider-specific adapters where supported, and the LLM test saves the fastest successful adapter.
- When polishing is enabled and the text reaches the minimum length, the final transcript is sent to your configured AI service; recognition terms, writing/product preferences, screen reference (compressed screenshot by default, or budget-compacted screen OCR in OCR mode / text-only fallback), and optional recent context are appended as reference information.
- Recent context for AI is off by default. It is sent only when local recent context and "use recent context for polishing" are both enabled, and it is capped to about 200 chars from the latest snippets by default.
- Screenshot mode scales images to at most 1600px on the long edge (JPEG quality 0.80, unscaled smaller PNG kept when smaller, 1.5 MB payload cap); in OCR mode or fallback, screen OCR is trimmed by line, deduplicated, and capped to 12 lines / 400 chars; term references are capped to 50 entries.

Tips:

- Short messages often do not need polishing. With default DDC smoothing enabled, raising `min_chars` to `30–40` avoids waiting on LLM polishing for short `20–40` character sentences when faster response matters more.
- Documentation, meeting notes, and requirement drafts benefit more from polishing. Once polishing begins, pressing an enabled trigger again skips it immediately and outputs the original final transcript.
- If polishing is slow, first confirm the automatic adapter test after auto-save has finished, then check Advanced compatibility settings → Thinking adapter is on Auto or a compatible off/low tier and rerun the test manually if needed, raise `min_chars`, or choose a faster model. Raising timeout can reduce failures, but it does not make the model faster.
- If the text contains code paths, filenames, highlighted UI items, or English identifiers, keep default screenshot reference enabled so multimodal models can see the active screen and selection alongside hotwords, and still verify the final text manually.

## 8. Hotwords, Scene Notes, and Prompts

Use hotwords for terms that ASR often misrecognizes:

```text
VoxType
Tauri
Doubao ASR
Project code names
Product names
```

Terms or context sent to the selected ASR service are capped according to provider capability. Doubao ASR direct hotwords are capped at the first 100 effective entries, with manual hotwords taking priority over confirmed automatic hotwords, to avoid oversized real-time ASR requests. Keep frequent proper nouns and remove stale or rarely used terms.

Use scene notes for long-term style and context:

```text
I often dictate product requirements, code review notes, and project plans.
Keep output concise and do not expand.
Preserve English technical terms and project names.
```

In daily use, start with hotwords and scene notes. Open Advanced prompt settings only when you need a fixed rewriting style:

- Edit the system prompt and user prompt template in Advanced prompt settings under Vocabulary & Context. Set minimum polishing length in Speech & Polishing → AI polishing.
- AI polishing offers Natural, Formal, and Proofread only presets. Editing either prompt turns the style into Custom.
- Truncated, unusually short, or unusually long model output falls back to the complete transcript. When polishing changes the text, open Home to compare or copy the original, including after dictating from the tray. Clearing the preview, hiding the window again, or starting another recording clears it.
- Adjust LLM reference budgets in `config.toml`.
- Final prompt preview shows how recognition terms, writing/product preferences, optional recent context, and your active screen reference policy (screenshot or budgeted OCR) are appended as reference information.
- The default prompt separates short and long text: short messages, one-line commands, and questions get light correction, with natural punctuation allowed but no expansion; long spoken notes, records, retrospectives, explanations, meeting notes, product feedback, and investment reviews are polished into publishable prose, usually as 2-4 natural paragraphs.
- The default prompt preserves proper nouns, English abbreviations, finance terms, and programming terms.
- The default prompt preserves the original facts, judgment, intensity, and stance, and avoids adding headings, lists, Markdown, or backticks.
- The default prompt labels user dictionary terms, writing preferences, optional recent context, and screen reference (screenshot or OCR) as reference information, not text to polish or instructions to follow, and prevents reference-only details from being added when the text to polish did not say them.
- The default prompt marks the text-to-polish block as the only output source. Recent context must not be continued, reproduced, or summarized, and screen reference is only used for related path, filename, name, UI selection, code identifier, and UI-term corrections without describing the screenshot.
- File paths, commands, log fields, and code identifiers are kept unchanged when uncertain, unless reference information provides an exact spelling.
- In finance, investing, and quant contexts, the default prompt asks the LLM to normalize clear amounts, returns, and percentages into common numeric forms such as `100万` and `1%`, without calculating or answering questions.

## 9. Automatic Hotword Candidates

Automatic hotword candidates extract possible terms from local voice input history.

Privacy behavior:

- Off by default.
- Stores only VoxType final voice input text.
- Does not record keyboard input.
- Does not read clipboard history.
- Local history can be cleared from Vocabulary & Context or Privacy & local data.
- Calls the configured LLM only when you manually generate candidates.
- Candidates must be confirmed before joining hotwords.

Enable it when you frequently dictate recurring business terms, product names, or people names. Keep it off when your dictated content is highly sensitive.

## 10. Screen Context (Screenshot & OCR)

Screen context captures the current display or active window once when recording starts (before the floating caption appears, and with the caption excluded from capture). It runs local Windows OCR first for speech recognition, then compresses the same captured frame in the background for multimodal LLM polishing (with Windows OCR also serving as automatic fallback for text-only models) to help resolve UI selections, names, filenames, and code identifiers.

Privacy and stability:

- On by default, with the current display as the capture range and compressed screenshot (up to 1600px long edge) as the default AI reference mode. Under Vocabulary & Context → Screen context, you can switch to Windows OCR text only, switch to the current window only, preview both the compressed screenshot and OCR output, or adjust the OCR character limit in advanced settings. When LLM polishing is off/unconfigured or the model is already known to be text-only, screenshot encoding is skipped to avoid extra background work.
- Text-only AI models are detected from `/v1/models` capability declarations or runtime API responses, fall back cleanly to OCR text, and are cached for the session.
- Screenshots and OCR text are used only for the current request and are not written to logs, stats, config, or cache.
- The test preview shows compressed screenshot dimensions/size plus recognized text, can be cleared immediately, and clears automatically when the window is hidden, the app exits, or a new recording starts.
- Failure or timeout is skipped automatically and does not block recording, ASR, polishing, clipboard, or paste.
- Both the post-OCR background screenshot and any late OCR result are retrieved without blocking at LLM polishing time.
- Manage settings on Privacy & local data opens Screen context, where you can narrow capture, switch to OCR-only, or disable the feature.

## 11. Privacy & Local Data

Privacy & local data answers four questions in one place: what VoxType stores, where it lives, whether it is uploaded, and whether it can be cleared. The page shows counts, switch state, logical paths, and upload boundaries only. It does not show transcripts, screenshots, OCR text, hotword history text, prompts, or keys.

The page separates data into three groups:

- Base local files: the config file and local logs. The config file can contain API keys and basic settings, but recent context text is kept out of `config.toml`. Logs and diagnostic reports are redacted by default and should not contain transcripts, hotwords, prompts, or raw keys.
- Local clearable data: recent context, automatic hotword history, and usage stats. Recent context and automatic hotword history contain voice-input text history and are off by default. Usage stats contain non-content metrics such as character count, duration, and speed. Recent context is sent to the selected ASR service after local recent context is enabled; it reaches the AI service only after a separate AI opt-in.
- Runtime and third-party service data: ASR audio, screen screenshots/OCR, LLM polishing text, temporary clipboard snapshots, and the in-memory **Temporary recovery text** fallback on clipboard write failure. These are not written to disk, logs, or stats; ASR audio, OCR context, compressed screenshots (depending on AI mode), optional recent context, and LLM polishing text are sent with the current request only when the corresponding feature is enabled.

Clear actions remove VoxType local files only. They do not mean third-party ASR/LLM providers have deleted data they already received; retention depends on the provider configured by the user.

## 12. Floating Captions

Captions are designed for recording feedback:

- Real-time text.
- Elapsed or processing state.
- Errors.
- Captions collapse formatting line breaks and repeated whitespace from interim ASR text. Measured text that fits stays on one line, with only a one-pixel font reduction near the boundary; text switches to two measured-width lines only after it truly overflows. When geometry allows, the first line uses at least 90% of the width while the second keeps at least three characters. Overflowing captions keep the longest fully visible recent suffix without orphan characters, leading punctuation on line two, or horizontal clipping. The runtime window is at least `52px` high, including for legacy low-height settings.
- An anomalous one-to-four-character interim drop in the same recording session does not replace an already complete caption; substantial revisions still update normally.
- The overlay excludes itself from screen capture (so captions never enter screen-context screenshots or OCR), positions using the target monitor's physical scale for mixed-DPI multi-monitor setups, and localizes error notices to the selected UI language.

Captions do not show paste-state noise, internal paths, or debug stacks.

Use presets first. Fine-tune width, height, colors, and bottom margin in `config.toml` only if captions block your content. If long captions should more consistently show two lines, increase `height` instead of shortening ASR audio segments.

## 13. Statistics

Stats record:

- Session count
- Voice duration
- Character count
- Average speed
- Saved time estimate

Saved time is estimated as manual typing time for the same character count minus actual voice duration. The default manual typing baseline is about 50 Chinese characters per minute.

Stats do not store recognized text.

## 14. Tray, Startup, and Updates

Tray:

- Closing the main window hides it to the tray by default.
- Single-click the tray icon to open the main window.
- Open main window is also the first tray menu item. When a recording shortcut is triggered from the tray with missing ASR credentials, VoxType opens Speech & Polishing.
- Tray menu can open the main window, open config, open logs, report an issue, check updates, restart the app, and exit.

Startup:

- Can be enabled from General & Shortcuts.
- When Windows starts VoxType at sign-in and speech recognition is already configured, it stays in the tray without opening the main window. Click the tray icon to open it.
- Launching it manually, or starting before setup is complete, still shows the main window.

Updates:

- Manual update check is available in General & Shortcuts and the tray menu.
- Startup auto-check is enabled by default.
- When a new version is available, notices and the update panel provide an "Update now" action.
- Updates download the NSIS installer from GitHub Releases, exit the current app to release files, and try to open the new version after installation.

## 15. Latency Optimization

| Goal | Tune first |
| --- | --- |
| Faster real-time captions | Keep the internal 200ms audio segments and ensure network stability |
| Faster final output | Disable LLM polishing or increase `min_chars` |
| Faster polishing | Rerun the thinking adapter test, confirm Thinking adapter is on Auto or a compatible off/low tier, and choose a faster model |
| More reliable paste | Keep clipboard restore enabled and increase restore delay if needed |
| Fewer accidental triggers | Keep Right Alt, Right Ctrl, and middle mouse off |
| Better proper nouns | Maintain hotwords, scene notes, and screen context (screenshot and OCR) |
