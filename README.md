# Echo Notes

Echo Notes is a Windows desktop app that listens to the **system audio your PC plays** — calls, videos, streams, presentations — transcribes it live, and turns the transcript into structured notes.

It is built with **Tauri 2** (Rust backend, React + TypeScript frontend) and runs as a small control window plus an optional always-on-top overlay.

## Features

- **System audio capture (WASAPI loopback)** — records what your speakers or headphones are playing. It never opens a microphone.
- **Voice activity detection (Silero VAD)** — runs locally to skip silence before any audio leaves the machine.
- **Live transcription (Deepgram)** — streaming speech-to-text with interim captions and punctuation.
- **Streaming notes (OpenAI)** — after a recording stops, the transcript is summarized into Markdown notes (summary, key points, decisions, action items). Notes stream into the UI as they are written.
- **Screen Assist (Vision)** — captures the **primary display** on Windows as JPEG, sends the capture to an OpenAI multimodal model, and streams the answer into a compact floating card (~360 px wide). Captures are never shown full-screen. The card is click-through by default and becomes interactive when you hover over it; drag it by its header. Multiple captures accumulate as **Pages** (up to 6 by default) that can be solved together. Includes a model switcher, a change-detecting screen loop, and footer controls labeled **Model**, **Solve**, **Add page**, **Reset**, and **Exit**.
- **Floating overlay** — always-on-top notes panel with timer, audio level meter, live captions, and notes. Click-through by default; can be unlocked from the tray menu or its own Lock button. Screen Assist uses a separate compact card window, so notes mode is unchanged.
- **Capture protection** — asks Windows to hide the overlay from screen shares and recordings; the Screen Assist card always excludes itself from capture.
- **Global shortcuts** — start or stop recording (default `Ctrl + Shift + E`), capture & solve with Screen Assist (`Ctrl + Shift + Q`), add a page (`Ctrl + Shift + A`), solve pages (`Ctrl + Shift + S`), switch between Screen Assist and the notes overlay (`Ctrl + Shift + 1`), and toggle the screen loop (`Ctrl + Shift + L`). All are configurable in Settings.
- **Tray app** — closing the window keeps Echo Notes running in the system tray so shortcuts and recordings continue.
- **Local files** — sessions are stored as JSONL, exports as Markdown, and settings in a local config file.

## Getting the Windows installer (GitHub Actions)

A GitHub Actions workflow (`.github/workflows/windows-build.yml`) builds the NSIS installer on a Windows runner. Binary runtime assets (Silero VAD model and ONNX Runtime DLL) are downloaded during the build by `scripts/fetch-resources.ps1` with pinned URLs and SHA-256 checksums.

1. Create an empty repository named `echo-notes` on GitHub (do not add a README or `.gitignore`).
2. From this project folder, push the code:

   ```bash
   git add .
   git commit -m "Build Echo Notes"
   git branch -M main
   git remote add origin https://github.com/<your-username>/echo-notes.git
   git push -u origin main
   ```

3. Open the repository on GitHub → **Actions** → **Windows build** → the run for your push.
4. Download the **echo-notes-windows-x64** artifact from the run's **Artifacts** section, unzip it, and run `Echo Notes_0.1.0_x64-setup.exe`.

The workflow also runs on pull requests, tags, and manual dispatch (**Run workflow**). Builds are pinned to pnpm 9.12.3 (from `package.json`), Node 20, and Rust 1.82.0.

Before uploading the artifact, the workflow runs the app's Screen Assist selftest against the release build. `echonotes.exe --selftest --screen` captures the primary display, encodes a JPEG, builds a 32×32 header thumbnail and a single-page vision request body, computes a 64-bit difference hash, and prints `SELFTEST_SCREEN_OK width=<w> height=<h> jpeg_bytes=<n> ms=<n> hash=<n> pages=<n>`. The workflow then runs `echonotes.exe --selftest --multi`, which captures two pages and checks the multi-page vision request body (`pages=2`). The job fails if either check does not pass.

The installer is not code-signed, so Windows SmartScreen may show an "Unknown publisher" warning. Choose **More info → Run anyway**.

## Using Echo Notes

1. **Add API keys** — on first launch the app opens on the **General** tab.
   - **Deepgram API key** (required for transcription): create one in the [Deepgram console](https://console.deepgram.com/).
   - **OpenAI API key** (optional, needed for notes and Screen Assist answers): create one at [platform.openai.com](https://platform.openai.com/api-keys). The default model for notes is `gpt-4o-mini`; you can change it on the General tab. Screen Assist uses its own vision model setting on the Screen Assist tab.
   - Save with **Save changes** or `Ctrl + S`.
2. **Record** — press **Start recording** or use the global shortcut (`Ctrl + Shift + E` by default). The overlay appears automatically while recording, showing elapsed time, audio level, and live captions.
3. **Stop** — press the shortcut again or click **Stop recording**. The session is saved to disk. If an OpenAI key is set, notes begin generating automatically; otherwise you can generate them later from the Session tab.
4. **Read and export** — review the transcript and notes side by side on the **Session** tab, regenerate notes, or click **Export .md** to write a Markdown file to `~/.echonotes/exports`.

### Settings tabs

| Tab | What it controls |
| --- | --- |
| **Session** | Recording controls, live transcript, notes, and links to the latest session/export files. |
| **General** | Deepgram and OpenAI API keys, OpenAI model, and the global shortcut recorder. |
| **Audio** | Which playback device to capture (system default or a pinned output device). |
| **Screen Assist** | Open or exit Screen Assist, Test capture, Screen Assist shortcuts, Pages limit, auto-solve, capture rate, JPEG quality, change threshold, vision model/detail/max tokens, and vision prompt. |
| **Overlay** | Click-through mode, capture protection, background opacity with live preview, and Show/Hide overlay buttons. |
| **Advanced** | Notes prompt, auto-export toggle, storage locations, app version, and Quit. |

### Overlay and tray

- **Click-through** is on by default for the notes overlay, so clicks pass through it to the app underneath. To move, resize, or click the notes overlay, enable **Allow Overlay Mouse Input** from the tray menu (or uncheck Click-through in the Overlay tab and save). When the overlay accepts mouse input, a **Lock** button appears in its header to turn click-through back on.
- While the overlay accepts mouse input and a recording is active, a **Stop** button is shown in the overlay header.
- **Screen Assist** in the tray menu switches between the compact Screen Assist card and the notes overlay; **Capture & Solve** captures the primary display and starts a fresh answer, entering Screen Assist if needed; **Add Page** and **Solve Pages** manage the Pages set; **Toggle Screen Loop** starts or stops the periodic capture loop.
- **Closing the control window hides it to the tray.** Quit completely from the tray menu (**Quit Echo Notes**) or from **Advanced → Quit app…** in the control window.

## Screen Assist (Vision)

Screen Assist captures your **primary display**, encodes the capture as JPEG, sends it to an OpenAI multimodal model, and streams the answer into a compact floating card. It works alongside audio recording: notes recording, Deepgram transcription, and the notes overlay are unchanged, and Screen Assist lives in its own `screen-overlay` window.

### The card

The card is about 360×220 px, transparent around its rounded edges, and positioned near the top-right of the primary display on first open.

- **Click-through by default.** The card ignores the mouse until the cursor enters its rectangle; a global mouse hook detects hover transitions and makes the card interactive only while the cursor is over it. When the cursor leaves, the card becomes click-through again. The footer controls fade in on hover and stay visible while an answer is streaming.
- **Header** (drag region): a 32×32 capture thumbnail (the capture itself is never shown full-screen), a status dot, the **Screen Assist** title, a pill showing the current vision model, a **Pages n/max** badge, and a close button. Drag the header to move the card; its position is remembered between sessions.
- **Pages popover**: click **Pages n/max** to see the collected page thumbnails. Each thumbnail has a remove button, so you can drop a page before solving.
- **Body**: when idle, shows compact shortcut hints for Capture & solve, Add page, and Solve pages. While a request is in flight it streams the model output as Markdown with a caret. When finished it shows the full answer; errors appear in a red alert box.
- **Footer** (visible on hover and while streaming):
  - **Model** cycles the vision model between `gpt-4o-mini` → `gpt-4o` → `gpt-4o-mini-2024-07-18` and saves the choice to Settings.
  - **Solve** sends the Pages currently collected to the vision model together.
  - **Add page** captures the primary display and appends it to Pages without calling the model (disabled when Pages are full).
  - **Reset** clears the Pages and the current answer.
  - **Exit** leaves Screen Assist and restores the notes overlay exactly as it was (position, size, click-through state, and visibility).

### Pages and controls

- **Capture & solve** (`Ctrl + Shift + Q`) clears Pages first, captures the primary display as Page 1, and streams a fresh answer.
- **Add page** (`Ctrl + Shift + A`) captures the primary display and appends it to Pages. Pages are capped by **Pages limit** (default 6, allowed 1–10); adding beyond the cap is rejected with a clear message.
- **Solve pages** (`Ctrl + Shift + S`) sends every collected Page in one request: one user message with one text block followed by one `image_url` block per Page.
- **Toggle Screen Assist** (`Ctrl + Shift + 1`) switches between the compact card and the notes overlay.
- **Toggle screen loop** (`Ctrl + Shift + L`) starts or stops periodic capture. Each pass compares a 64-bit difference hash with the previous frame and only reacts when the screen changes beyond **Change threshold** (default 6). With **Auto-solve** on (default), a changed frame becomes Page 1 of a fresh answer; with it off, the loop only updates the header thumbnail.
- **Reset** clears Pages, the capture thumbnail, the current answer, and the loop's remembered frame hash.

### First use

1. Add an **OpenAI API key** on the **General** tab and save. Capture and Test capture work without a key, but Screen Assist answers need one. Choose the vision model, image detail, and token limit on the **Screen Assist** tab.
2. Open the **Screen Assist** tab and click **Test capture**. This captures the primary display once and reports the frame size in a toast without calling OpenAI.
3. Click **Open Screen Assist**, choose **Screen Assist** from the tray menu, or press `Ctrl + Shift + 1` to switch to Screen Assist.
4. Press `Ctrl + Shift + Q` (or hover the card and click **Solve** after adding pages) to capture the screen and stream an answer. Press `Ctrl + Shift + A` (or **Add page**) to add another capture, then `Ctrl + Shift + S` (or **Solve**) to ask about all collected pages together. Press `Ctrl + Shift + L` to toggle the periodic loop.

Capture requires **Windows 10/11 x64**. On other platforms, Screen Assist capture commands report that they are unsupported.

### Hotkeys

| Default shortcut | Action |
| --- | --- |
| `Ctrl + Shift + E` | Start or stop notes recording |
| `Ctrl + Shift + Q` | Capture & solve: clear Pages, capture the primary display, and stream a fresh answer |
| `Ctrl + Shift + A` | Add page: capture the primary display and append it to Pages |
| `Ctrl + Shift + S` | Solve pages: ask the vision model about the current Pages set |
| `Ctrl + Shift + 1` | Switch between Screen Assist and the notes overlay |
| `Ctrl + Shift + L` | Toggle the screen loop while Screen Assist is open |

All six shortcuts are configurable: recording on the **General** tab and the five Screen Assist shortcuts on the **Screen Assist** tab. Duplicate or unavailable combinations are rejected, and the previous shortcuts stay active. Existing configs that used the old `frameHotkey` setting keep that shortcut as the new **Add page** shortcut.

### Screen Assist settings

| Setting | What it controls |
| --- | --- |
| **Open Screen Assist / Exit Screen Assist** | Enters or leaves Screen Assist, showing or hiding the compact card and swapping with the notes overlay. |
| **Test capture** | Captures the primary display once and reports the PNG frame size; does not call OpenAI. |
| **Capture & solve shortcut** | Global shortcut for clearing Pages, capturing, and answering (default `Ctrl + Shift + Q`). |
| **Add page shortcut** | Global shortcut for appending a capture to Pages without calling the model (default `Ctrl + Shift + A`). |
| **Solve pages shortcut** | Global shortcut for sending the collected Pages to the vision model together (default `Ctrl + Shift + S`). |
| **Toggle Screen Assist shortcut** | Global shortcut for switching between Screen Assist and notes mode (default `Ctrl + Shift + 1`). |
| **Toggle screen loop shortcut** | Global shortcut for starting or stopping the screen loop (default `Ctrl + Shift + L`). |
| **Pages limit** | Maximum number of Pages kept in one request, from 1 to 10 (default 6). |
| **Auto-solve in the screen loop** | When on (default), the loop asks the vision model about each changed frame. When off, it only captures and updates the header thumbnail. |
| **Capture rate** | How often the screen loop captures the display: every 2 seconds (0.5 fps), every second (1 fps, default), every 0.5 seconds (2 fps), or every 0.25 seconds (4 fps). |
| **JPEG quality** | JPEG quality for the image sent to OpenAI, from 30 to 90 (default 70). Captures are scaled to at most 1600 px on the long edge. |
| **Change threshold** | Maximum 64-bit difference-hash distance that still counts as an unchanged frame, from 0 to 32 (default 6). |
| **Vision model** | OpenAI multimodal model used for Screen Assist answers (default `gpt-4o-mini`). The card's **Model** button cycles through `gpt-4o-mini`, `gpt-4o`, and `gpt-4o-mini-2024-07-18`. |
| **Image detail** | OpenAI image detail hint: `low` (default), `high`, or `auto`. |
| **Max answer tokens** | Upper bound on answer tokens returned by the vision model, from 50 to 1000 (default 300). |
| **Vision prompt** | System instruction sent with every request. **Reset default** restores the built-in prompt. |

### Privacy for Screen Assist

- Captures run locally on your PC. Captured Pages, thumbnails, and answers are kept in memory while Screen Assist is active and are not written under `~/.echonotes/`.
- During **Capture & solve**, **Solve pages**, and the screen loop with **Auto-solve** on, the captured JPEGs for every Page, the vision prompt, and your OpenAI API key (plus the selected vision model and image detail from the Screen Assist tab) are sent to OpenAI to produce the answer. **Test capture** and **Add page** do not call OpenAI.
- The compact Screen Assist card **always** excludes itself from capture (`WDA_EXCLUDEFROMCAPTURE`, falling back to `WDA_MONITOR` on older Windows builds), so it never appears in its own captures. The notes overlay is hidden while Screen Assist is open.
- **Capture protection** on the Overlay tab applies to the notes overlay. The Screen Assist card keeps capture protection on regardless of that setting.
- Screen Assist captures the **primary display only**.

## How it works

```
WASAPI loopback (16 kHz mono)
   └──► Silero VAD gate (500 ms pre-roll, 600 ms hangover)
          └──► Deepgram live WebSocket ──► partial + final transcript lines
                                                └──► session JSONL on disk
                                                       └──► OpenAI streaming notes (SSE)
                                                              └──► notes in UI + Markdown export
```

- **Audio capture** (`src-tauri/src/audio/`): captures the selected render endpoint or follows the Windows default output device, downmixes to mono, resamples to 16 kHz, and emits 20 ms frames.
- **VAD** (`src-tauri/src/vad.rs`): runs the Silero VAD ONNX model locally via ONNX Runtime. If the model cannot run, Echo Notes falls back to streaming all audio so recording still works.
- **Transcription** (`src-tauri/src/stt.rs`): streams 16-bit PCM to Deepgram (`nova-3`, `linear16`, 16 kHz) over a binary WebSocket with keep-alive messages.
- **Notes** (`src-tauri/src/llm.rs`): shares a streaming OpenAI chat-completions client; notes generation renders chunks as Markdown.
- **Screen Assist** (`src-tauri/src/capture.rs`, `vision.rs`, `commands.rs`): captures the primary display, encodes a downscaled JPEG per Page (or PNG for Test capture), builds a 32×32 PNG header thumbnail and 160 px JPEG page thumbnails, computes a 64-bit difference hash for the screen loop, and streams vision answers from OpenAI using the shared chat-completions client. Multi-page requests send one user message with a text block followed by one `image_url` block per Page.
- **Hover-to-interact** (`src-tauri/src/hover.rs`, `win32.rs`): a `WH_MOUSE_LL` hook on a dedicated thread throttles cursor updates to ~30 Hz, tracks the `screen-overlay` window rectangle, and toggles `set_ignore_cursor_events` only on inside/outside transitions (keeping the card interactive while the left button is held during a header drag). It runs only while Screen Assist is open.
- **Storage** (`src-tauri/src/session.rs`, `config.rs`): sessions are appended to `~/.echonotes/sessions/<id>.jsonl` as they are recorded; exports are written to `~/.echonotes/exports/<id>.md`. Screen Assist Pages, thumbnails, and answers are kept in memory only.

## Privacy and data

All application data stays under `~/.echonotes/` on your PC:

| Path | Contents |
| --- | --- |
| `~/.echonotes/config.json` | Settings, including API keys stored in plain text. Treat this file like a password. |
| `~/.echonotes/sessions/<id>.jsonl` | Transcript lines and notes for each session. |
| `~/.echonotes/exports/<id>.md` | Markdown exports, written when you export or when auto-export is enabled. |

Network traffic only goes to:

- **Deepgram** — while recording, and only the audio segments that pass the VAD gate.
- **OpenAI** — when generating notes (transcript text plus your notes prompt) and when Screen Assist answers captures (the captured JPEGs, your vision prompt, and your OpenAI API key).

Screen Assist capture and encoding run entirely on your machine. The VAD model and screen-capture exclusion feature also run locally.

## Notes on audio capture and capture protection

- Echo Notes captures **system audio playback**, not microphone input. If nothing is audible on the selected output device, there is nothing to transcribe.
- With **System default output**, Echo Notes follows the current default playback device, including when it changes mid-recording. If you pin a specific device and it is disconnected, the app reports an error and you need to pick another output.
- Protected content (for example some DRM audio) may be silent to loopback capture.
- **Hide overlay from screen capture** uses `SetWindowDisplayAffinity` with `WDA_EXCLUDEFROMCAPTURE` (supported on Windows 10 version 2004 and later) and falls back to `WDA_MONITOR` on older builds. Some third-party capture tools may still capture protected windows or may show a black rectangle where the overlay is.
- The compact Screen Assist card always applies the same capture exclusion (`WDA_EXCLUDEFROMCAPTURE`, falling back to `WDA_MONITOR`), so no hide/show step is needed around a capture. The notes overlay is hidden while Screen Assist is open.

## Building locally on Windows

Prerequisites:

- Windows 10/11 x64
- [Node.js 20](https://nodejs.org/) and pnpm 9.12.3 (`corepack enable` picks it up from `package.json`)
- Rust 1.82.0 with the `x86_64-pc-windows-msvc` toolchain and the Visual Studio C++ build tools
- Microsoft Edge WebView2 Runtime (preinstalled on Windows 11 and current Windows 10)

Then, from the project root in PowerShell:

```powershell
./scripts/fetch-resources.ps1
pnpm install --frozen-lockfile
pnpm tauri dev                       # run the app in development
pnpm tauri build --bundles nsis -- --locked   # build the NSIS installer
```

The installer is written to `src-tauri/target/release/bundle/nsis/`.

`scripts/fetch-resources.ps1` downloads the Silero VAD model (`v6.3`) and ONNX Runtime `1.20.0` DLL into `src-tauri/resources/` and verifies their SHA-256 checksums. Those two binary files are excluded from git; the workflow runs the same script.

`pnpm build` alone type-checks and builds the React frontend without compiling the Rust backend.

To check primary-display capture, JPEG encoding, and the vision request body locally on Windows, run:

```powershell
./src-tauri/target/release/echonotes.exe --selftest --screen
./src-tauri/target/release/echonotes.exe --selftest --multi
```

`--screen` prints `SELFTEST_SCREEN_OK width=<w> height=<h> jpeg_bytes=<n> ms=<n> hash=<n> pages=1`; `--multi` captures two pages and prints `pages=2` after verifying the multi-page request has one text block plus one image block per Page. Both exit `0` on success, or print `SELFTEST_SCREEN_FAIL <reason>` and exit `1`. The GitHub Actions workflow runs both after building the NSIS installer.

## Project structure

```
echo-notes/
├── .github/workflows/windows-build.yml   # CI: builds the Windows NSIS installer
├── scripts/
│   ├── fetch-resources.ps1               # downloads VAD model + ONNX Runtime (verified)
│   └── generate-icons.py                 # regenerates app icons
├── src/                                  # React + TypeScript frontend
│   ├── components/                       # control window tabs, overlays, shared UI
│   │   ├── ScreenOverlay.tsx             # compact Screen Assist card (screen-overlay window)
│   │   ├── OverlayWindow.tsx             # notes overlay (overlay window)
│   │   └── control/ScreenTab.tsx         # Screen Assist settings tab
│   ├── hooks/useAppEvents.ts             # event subscriptions + startup hydration
│   ├── lib/                              # formatting, clipboard, Tauri helpers
│   ├── api.ts / types.ts                 # typed Tauri command wrappers
│   └── store.ts                          # Zustand app state
└── src-tauri/                            # Rust backend
    ├── src/
    │   ├── audio/                        # WASAPI loopback capture and resampling
    │   ├── capture.rs                    # primary-display capture + JPEG/thumbnails/dhash
    │   ├── vision.rs                     # streaming Screen Assist vision answers (multi-page)
    │   ├── hover.rs                      # hover-to-interact for the compact card
    │   ├── vad.rs                        # Silero VAD + speech gate
    │   ├── stt.rs                        # Deepgram WebSocket client
    │   ├── llm.rs                        # shared OpenAI streaming client
    │   ├── pipeline.rs                   # recording lifecycle and notes overlay control
    │   ├── session.rs                    # JSONL sessions and Markdown exports
    │   ├── commands.rs                   # Tauri command handlers
    │   ├── hotkey.rs / tray.rs / win32.rs
    │   └── config.rs / state.rs / events.rs
    ├── capabilities/default.json         # Tauri permissions
    ├── resources/                        # fetched binaries live here (gitignored)
    └── tauri.conf.json                   # windows, bundle, resources
```

## Troubleshooting

- **"Add your Deepgram API key to start transcribing."** — Enter a key on the General tab and save.
- **"Silero VAD model ... was not found" or "ONNX Runtime ... was not found"** — Run `./scripts/fetch-resources.ps1` from the project root, then rebuild.
- **Shortcut warning on launch** — The saved shortcut was already registered by another app. Open the warning banner or General tab, record a different combination, and save.
- **Notes error mentioning the OpenAI API key** — Add or replace the OpenAI key on the General tab and save, then click **Generate** on the Session tab.
- **No sound is transcribed** — Make sure audio is actually playing through the output device selected on the Audio tab. For a pinned device, confirm it is still connected.
- **Recording stops with a device error** — Reconnect the output device or choose **System default output** on the Audio tab.
- **The overlay is visible in a screen share** — Turn on **Hide overlay from screen capture** on the Overlay tab (requires Windows 10 2004 or later) and save.
- **Screen Assist reports that capture is unsupported** — Screen Assist capture requires Windows 10/11 x64. On other platforms these commands are not available; audio recording and notes continue to work where supported.
- **The Screen Assist card ignores clicks** — The card is click-through until the cursor is over it. Hover over the card to reveal the footer controls; drag the header to move it. If the card is hidden, use the tray menu or the `Ctrl + Shift + 1` shortcut to show it again.
- **Screen Assist asks for an OpenAI API key** — Add or replace the OpenAI key on the General tab and save, then press `Ctrl + Shift + Q` (or **Solve**) again. Capture, Add page, and Test capture still work without a key.
- **"Pages are full"** — Remove a page from the **Pages** popover, click **Reset**, or raise **Pages limit** on the Screen Assist tab (maximum 10).
- **The screen loop does not update the answer** — The loop only asks the vision model when the 64-bit difference hash changes beyond **Change threshold** and **Auto-solve** is on. Lower the threshold on the Screen Assist tab, turn Auto-solve on, or press `Ctrl + Shift + Q` to force a fresh answer.
- **Screen Assist capture fails** — Screen Assist captures the primary display only. Make sure the primary display is active and not locked, then try **Test capture** on the Screen Assist tab.
