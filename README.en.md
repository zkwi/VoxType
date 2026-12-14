# VoxType · Open-source voice typing for Windows

VoxType (声写) turns speech into text on Windows 10 and Windows 11. Place the cursor in a chat, browser form, or document. Press `Ctrl + Q` to start dictation and press it again to paste the final transcript at the cursor.

**[Download for Windows x64](https://github.com/zkwi/VoxType/releases/latest)** · [Setup guide](docs/wiki/Setup-Guide-English.md) · [Troubleshooting](docs/wiki/Troubleshooting-English.md) · [简体中文](README.md)

## 1. Speech-to-text and live captions

Dictation requires an internet connection and your own credentials for either [Doubao streaming ASR](docs/wiki/Setup-Guide-English.md#doubao-asr-setup) or [Alibaba Cloud FunASR](docs/wiki/Setup-Guide-English.md#alibaba-cloud-funasr-setup). AI editing is off by default.

- **Live captions** show interim text, processing status, and errors. VoxType waits for the provider's final result before pasting.
- **Custom vocabulary and screen context** help with names, products, and technical terms. Add hotwords or let Windows OCR read text from the current display or window.
- **Optional AI editing** uses an OpenAI-compatible model of your choice to polish longer passages. Short phrases can go straight to the input field.
- **Clipboard restore** brings back the previous clipboard contents when possible. Select clipboard-only mode to paste manually.
- **Privacy controls** let you manage screen context and history. Usage statistics store metrics such as character counts, duration, and speed. [See what goes to the cloud](#what-goes-to-cloud-services).

<img src="screenshots/voxtype-0.18.0-home-en.png" alt="VoxType Home with a custom shortcut, settings summary, and sample usage" width="820">

## 2. Install VoxType and start dictating on Windows

1. Download `VoxType_*_x64-setup.exe` from **Assets** on the [latest release](https://github.com/zkwi/VoxType/releases/latest). Run the installer and open VoxType from the Start menu.
2. In **Speech & Polishing**, choose Doubao or Alibaba Cloud, enter the credentials, and test the connection. For Doubao, start with the API key from the new speech console.
3. Open Notepad, press `Ctrl + Q`, say a sentence, and press the shortcut again. Once the text appears at the cursor, try dictating in your usual apps. To use Right Alt, Right Ctrl, or the middle mouse button, go to **General & Shortcuts → Start voice input**.

The microphone status, triggers, and settings summary on Home open their respective settings. Choose **View usage details** to open Analytics. The Home footer shows the lifetime counts from local usage history.

### Frequently asked questions

#### Does VoxType work offline? Is it free?

The desktop client is open source under the [MIT license](LICENSE). Dictation sends audio to your chosen cloud provider and requires a connection. Each provider sets its own rates and free quotas for recognition and optional editing.

#### Can I dictate in Chinese and English with my existing keyboard layout?

Yes. VoxType pastes the transcript through the clipboard. For mixed Chinese and English, start with the speech provider's default language setting and add names or technical terms as [hotwords](docs/wiki/Setup-Guide-English.md#hotwords).

#### Why do I see captions but no text in the target app?

Wait for the final result and check that the app allows pasting. Switch to clipboard-only mode, dictate again, and press `Ctrl + V` to test manual paste. [Troubleshoot missing text after recognition](docs/wiki/Troubleshooting-English.md#recognition-works-but-text-is-not-pasted).

### Microphone and first input

- Allow desktop apps to access the microphone in Windows Settings → Privacy & security → Microphone.
- If you have multiple microphones, select one in General & Shortcuts → Microphone. Refresh the list after connecting or reconnecting a device.
- The connection test checks service access and credentials. If no words appear, [check microphone capture and recognition](docs/wiki/Troubleshooting-English.md#no-text-was-recognized).

### Main window and tray

The minimum main-window size is `960 × 640`. Closing the window hides it to the tray by default, where enabled recording triggers remain available.

| Action | Result |
| --- | --- |
| Left-click the tray icon | Open or restore the main window |
| Choose **Open main window** from the tray menu | Restore the window from the tray |
| Choose **Check updates** | Open the window and check for a newer release |
| Choose **Exit** | Close VoxType |
| Trigger recording from the tray before configuring ASR | Open Speech & Polishing |

General & Shortcuts includes the window close behavior and launch at Windows sign-in. A configured app can stay in the tray when launched at sign-in.

Visit the [VoxType Wiki](https://github.com/zkwi/VoxType/wiki) for help with [recording shortcuts](docs/wiki/Feature-Guide-English.md#3-global-triggers) and [reducing dictation latency](docs/wiki/Feature-Guide-English.md#15-latency-optimization).

### Reading input feedback

| Feedback | What to do |
| --- | --- |
| Home says setup is required | Fill in and test the current provider's credentials in Speech & Polishing |
| Interim text appears in the caption | Keep speaking and wait for final output after stopping |
| The caption reports a microphone startup failure | Check Windows permissions or the input device, then retry |
| No audio received | On Home, select **Open Options** to check the input device. Check microphone access in Windows and try again. |
| VoxType says it copied the text | Press `Ctrl + V` if the target app did not paste it |
| Clipboard write or paste fails | Open Home's **Temporary recovery text** card to retry **Copy text** or expand and copy manually |

See [Troubleshooting](docs/wiki/Troubleshooting-English.md) for common Doubao error codes (`45000002`, `45000081`, `45000151`, `55000031`) and clipboard lock diagnostics.

## 3. Configuration at a glance

### Speech & Polishing

| Service | In-app settings |
| --- | --- |
| Doubao speech console API Key | Enter the API Key from the new speech console |
| Legacy Doubao console | Enter the App Key and Access Key |
| Volcengine Ark Agent Plan | Enter the dedicated Agent Plan API Key and use the fixed resource plan |
| Alibaba Cloud Bailian FunASR | Enter the API Key and Workspace ID, and choose settings for your account's region |
| Optional LLM editing | Enter an OpenAI-compatible Base URL, API Key, and model name |

For standard Doubao access, select the hourly or concurrent resource plan available on your account under advanced ASR settings. Each authentication mode keeps its own credentials.

Speech recognition is enough for basic dictation. Under Speech & Polishing → AI polishing, you can test the model connection, enable polishing, and set its minimum length; auto-adaptation prefers the model's lowest supported reasoning tier (or compatible off strategy) and reserves extra polishing output headroom for models that still emit reasoning tokens, falling back to the original transcript if truncated, unusually short, or unusually long. In Vocabulary & Context, you can edit the system prompt and user prompt template, preview the prompt, or restore the default.

Choose Natural, Formal, or Proofread only under AI polishing. Once polishing starts (even before the floating caption switches to the polishing label), press an enabled trigger again to skip polishing immediately and output the original transcript. When polishing changes the text, Home lets you compare or copy the original until you hide the window or start another recording.

After dictating from the tray, you can open Home to recover the original transcript. Hiding the main window again clears the preview.

### Recording triggers and output

| Setting | Default | How it works |
| --- | --- | --- |
| Main shortcut | On, `Ctrl + Q` | Record another combination or switch it off |
| Right Alt | Off | Release Right Alt to toggle recording when enabled |
| Right Ctrl | Off | Release Right Ctrl to toggle recording when enabled |
| Middle mouse | Off | Press the middle button to toggle recording when enabled |
| Paste method | `Ctrl + V` | Also supports `Shift + Insert` and clipboard-only output |
| Restore clipboard after paste | On | VoxType verifies the write before closing the clipboard. It checks the sequence again under the restore lock and compares text if the sequence changed or is unavailable. New or unverified content is left intact |
| Mute system audio during recording | Off | Enable in Microphone settings to mute until recording ends |

A `700ms` accidental-press guard applies right after stopping recording so a quick double press does not discard the dictation; pressing an enabled trigger after that window interrupts waiting and starts a new recording.

Backup triggers pause while you capture a new main shortcut. They resume when capture ends or loses focus.

All backup triggers are off by default with no low-level keyboard/mouse hooks installed; hooks are only installed on demand when you enable a trigger, and VoxType takes over that key while enabled. With Right Ctrl enabled, Left Ctrl still works for copying, pasting, and the main shortcut. Turn off the Right Ctrl switch to use Right Ctrl combinations in other apps again.

A valid shortcut combination is saved automatically. Press Esc or use Tab to move focus and keep the previous shortcut. Tab combinations with modifiers can be recorded.

### Vocabulary, writing context, and screen context

- **Hotwords** help with names, product names, acronyms, and technical terms.
- **Writing context** describes preferences and use cases such as support tickets or meeting notes.
- **Screen context** is on by default. When recording starts (before the floating caption appears, and with the caption excluded from capture), VoxType captures the current display or window once, runs local Windows OCR first for speech recognition, and then compresses the same frame in the background (up to 1600px on the long edge) for multimodal LLM polishing (skipping encoding when polishing is off/unconfigured or on text-only models, which fall back to OCR automatically). Under Vocabulary & Context → Screen context, you can change the capture scope, switch back to Windows OCR text only, preview both the compressed screenshot and OCR output, or adjust the OCR character limit in advanced settings.
- **Recent context** is off by default. Enable it for continuous dictation, with a separate switch for LLM use.
- **Automatic hotword candidates** are off by default. When enabled, local history can be used to generate candidates for you to review.

The app saves settings automatically. Consult the example config and feature guide for advanced parameters and their allowed values. [Example config](config.example.toml) · [Feature guide](docs/wiki/Feature-Guide-English.md)

### Choosing settings for your workflow

- For short messages, you can use ASR on its own. For meeting notes, enable LLM editing and set the minimum length to suit your dictation.
- If another app uses `Ctrl + Q`, record a different combination or enable a single extra trigger.
- Keep current display screenshot mode enabled when dictating against code, docs, or highlighted UI selections; switch to the active window only when it holds all relevant context, or choose OCR text only if you do not want images sent to your LLM.
- Try clipboard-only output in remote desktops and apps that restrict automatic paste.

## 4. Privacy and local data

These are the default locations for installed builds. Existing config or stats files can keep their previous locations. See Privacy & local data for the locations in use.

| Data | Default location | Contents and defaults |
| --- | --- | --- |
| Config | `%APPDATA%\VoxType\config.toml` | Settings and any API credentials entered by the user |
| Logs | `%LOCALAPPDATA%\VoxType\logs\voice_input.log` | Redacted events, excluding transcripts and raw credentials |
| Usage stats | `voice_input_stats.jsonl` next to the installed app | Dates, counts, duration, and speed |
| Recent context | `context/recent_context.jsonl` next to the config | Off by default. Stores recent recognition segments when enabled |
| Automatic hotword history | `context/hotword_history.jsonl` next to the config | Off by default. Stores local text history for hotword candidates when enabled |

### What goes to cloud services

| Feature | Data sent to the selected service |
| --- | --- |
| Speech recognition | The current recording and any enabled hotwords, writing context, Windows OCR text, and recent context |
| LLM editing | Final recognition text meeting the length threshold, plus enabled reference context (compressed screenshot by default with automatic OCR fallback on text-only models, or budget-compacted OCR text in OCR mode) |
| Manual hotword generation | Local history snippets used to extract candidates |

Windows captures the screen and performs OCR locally without writing screenshots or screen text to config, logs, or stats; data is only transmitted for the active turn when enabled. Clipboard snapshots are kept only for the active paste and a short-lived in-memory cache (automatically released after 5 minutes, or earlier when a change is detected, restore is turned off, clipboard-only mode is used, or you copy manually). Both the Home transcript preview and the **Temporary recovery text** fallback shown on clipboard write failure live in session memory only—never written to logs, stats, or disk—and clear automatically on the next recording, next successful output, or manual clear.

Privacy & local data offers controls to clear recent context, hotword history, and stats. The provider manages retention of any data it has already received.

### Local privacy controls

- To exclude screen captures, screen text, and previous dictation, turn off screen context and leave recent context off; to keep screen assistance text-only without uploading images to your LLM, set AI polishing reference to Windows OCR text only.
- You can enable recent context for ASR. LLM editing can use that context only after a separate opt-in.
- If you enable automatic hotword history, you can clear the local history after generating candidates.

General & Shortcuts can copy a redacted diagnostic report for troubleshooting. Check screenshots and attachments for personal data before sharing. [Security and privacy reporting](SECURITY.md)

## 5. Development and local checks

Prepare the following on a Windows development machine.

- Node.js 22.17 or later and npm.
- Stable Rust and Cargo with the Windows MSVC toolchain.
- Visual Studio C++ Build Tools, the Windows SDK, and Microsoft Edge WebView2 Runtime.

### Install and run in development

From the repository root:

```powershell
npm install
npm run tauri dev
```

The development build uses a local config in the repository. Use `config.example.toml` as the starting point for `config.toml`, and keep service credentials on your machine.

### Check and build

```powershell
npm run ai:check
npm run build
```

`ai:check` runs frontend and Rust checks, tests, governance validation, and secret scanning. `build` creates the frontend static files. Follow the maintenance guide for release preflight and Windows installer builds.

| Individual check | Command |
| --- | --- |
| Frontend types | `npm run check` |
| Frontend unit tests | `npm run test:unit` |
| Documentation and version consistency | `npm run check:governance` |
| Secret scanning | `npm run scan:secrets` |

- [Contributing](CONTRIBUTING.md) · [Architecture](ARCHITECTURE.md)
- [Maintenance guide](docs/maintenance-guide.en.md) · [Documentation index](docs/README.md)
- [Changelog](CHANGELOG.md) · [Public roadmap](ROADMAP.md)

## 6. License and third-party services

VoxType is open source under the MIT License. You may use, modify, and distribute it as long as you retain the copyright and license notices. The software is provided as is, without warranty. [MIT License](./LICENSE)

VoxType runs locally as a desktop client and connects directly to the providers you select. It has no built-in commercial relay. Doubao Speech, Alibaba Cloud Bailian FunASR, and optional LLM services manage their own API credentials, billing, and data processing under their respective terms and privacy policies.

Use the support and security channels for the appropriate type of report. [Support](SUPPORT.md) · [Issues](https://github.com/zkwi/VoxType/issues) · [Security reporting](SECURITY.md)
