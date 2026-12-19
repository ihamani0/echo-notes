# Echo Notes

Echo Notes is a Windows desktop app that listens to the **system audio your PC plays** — calls, videos, streams, presentations — transcribes it live, and turns the transcript into structured notes.

It is built with **Tauri 2** (Rust backend, React + TypeScript frontend) and runs as a small control window plus an optional always-on-top overlay.

## Features

- **System audio capture (WASAPI loopback)** — records what your speakers or headphones are playing. It never opens a microphone.
- **Voice activity detection (Silero VAD)** — runs locally to skip silence before any audio leaves the machine.
- **Live transcription (Deepgram)** — streaming speech-to-text with interim captions and punctuation.
- **Streaming notes (OpenAI)** — after a recording stops, the transcript is summarized into Markdown notes (summary, key points, decisions, action items). Notes stream into the UI as they are written.
- **Screen Assist (Vision)** — captures the **primary display** on Windows as JPEG, sends it to an OpenAI multimodal model, and streams the answer into a cursor-following card inside a full-screen overlay. Includes a drag handle, a change-detecting screen loop, and controls labeled **Solve**, **Capture**, **Loop**, **Reset**, **Click-through**, and **Exit**.
- **Floating overlay** — always-on-top panel with timer, audio level meter, live captions, and notes. Click-through by default; can be unlocked from the tray menu or its own Lock button.
- **Capture protection** — asks Windows to hide the overlay from screen shares and recordings.
- **Global shortcuts** — start or stop recording (default `Ctrl + Shift + E`), capture and solve with Screen Assist (`Ctrl + Shift + Q`), add a Screen Assist page (`Ctrl + Shift + W`), and switch between Screen Assist and the notes overlay (`Ctrl + Shift + 1`). All are configurable in Settings.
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

Before uploading the artifact, the workflow runs the app's Screen Assist selftest (`echonotes.exe --selftest --screen`) against the release build. It captures the primary display on the Windows runner, encodes a JPEG, computes a 64-bit difference hash, and prints `SELFTEST_SCREEN_OK width=<w> height=<h> jpeg_bytes=<n> hash=<n>`; the job fails if capture or JPEG encoding does not work.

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
| **Screen Assist** | Open or exit Screen Assist, Test capture, Screen Assist shortcuts, capture rate, JPEG quality, change threshold, drag handle, vision model/detail/max tokens, and vision prompt. |
| **Overlay** | Click-through mode, capture protection, background opacity with live preview, and Show/Hide overlay buttons. |
| **Advanced** | Notes prompt, auto-export toggle, storage locations, app version, and Quit. |

### Overlay and tray

- **Click-through** is on by default, so clicks pass through the overlay to the app underneath. To move, resize, or click the overlay, enable **Allow Overlay Mouse Input** from the tray menu (or uncheck Click-through in the Overlay tab and save). When the overlay accepts mouse input, a **Lock** button appears in its header to turn click-through back on.
- While the overlay accepts mouse input and a recording is active, a **Stop** button is shown in the overlay header.
- **Screen Assist** in the tray menu switches between Screen Assist and the notes overlay; **Capture & Solve** captures the primary display and starts a fresh answer, entering Screen Assist if needed.
- **Closing the control window hides it to the tray.** Quit completely from the tray menu (**Quit Echo Notes**) or from **Advanced → Quit app…** in the control window.

## Screen Assist (Vision)

Screen Assist captures your **primary display**, encodes the frame as JPEG, sends it to an OpenAI multimodal model, and streams a two-line answer into a cursor-following card inside a full-screen overlay. It works alongside audio recording: notes recording, Deepgram transcription, and the notes overlay are unchanged.

### What the overlay shows

- The latest captured frame fills the primary display behind the controls.
- A cursor-following, non-clickable answer card streams the model output and then shows the headline and a one-line explanation. When **Show drag handle** is on (default), the card has a 24×24 corner handle: drag it to pin the card elsewhere; double-click it to make the card follow the cursor again. While dragging, click-through is temporarily disabled so the pointer reaches the handle.
- A control bar along the bottom has buttons labeled **Solve**, **Capture**, **Loop**, **Reset**, **Click-through**, and **Exit**:
  - **Solve** captures the primary display and streams a fresh answer from the vision model.
  - **Capture** captures a fresh frame without calling the vision model.
  - **Loop** toggles periodic capture: each pass compares a 64-bit difference hash with the previous frame and only asks the model when the screen changes (default threshold 6).
  - **Reset** clears the captured frame, current answer, and stops the loop.
  - **Click-through** makes the overlay pass mouse input to the app underneath; restore interactivity from the tray menu (**Allow Overlay Mouse Input**).
  - **Exit** leaves Screen Assist, returns the overlay to notes mode, and restores its previous position, size, click-through state, and visibility.

### First use

1. Add an **OpenAI API key** on the **General** tab and save. Capture and Test capture work without a key, but Screen Assist answers need one. Choose the vision model, image detail, and token limit on the **Screen Assist** tab.
2. Open the **Screen Assist** tab and click **Test capture**. This captures the primary display once and reports the frame size in a toast without calling OpenAI.
3. Click **Open Screen Assist**, choose **Screen Assist** from the tray menu, or press `Ctrl + Shift + 1` to switch to Screen Assist.
4. Press `Ctrl + Shift + Q` (or **Solve** in the overlay) to capture the screen and stream an answer. Press `Ctrl + Shift + W` (or **Capture**) to refresh the frame without calling the model. Press `Ctrl + Shift + L` (or **Loop**) to toggle periodic capture and answer.

Capture requires **Windows 10/11 x64**. On other platforms, Screen Assist capture commands report that they are unsupported.

### Hotkeys

| Default shortcut | Action |
| --- | --- |
| `Ctrl + Shift + E` | Start or stop notes recording |
| `Ctrl + Shift + Q` | Capture the primary display and stream a fresh answer |
| `Ctrl + Shift + W` | Capture the primary display without calling the vision model |
| `Ctrl + Shift + 1` | Switch between Screen Assist and the notes overlay |
| `Ctrl + Shift + L` | Toggle the screen loop while Screen Assist is open |

All five shortcuts are configurable: recording on the **General** tab and the four Screen Assist shortcuts on the **Screen Assist** tab. Duplicate or unavailable combinations are rejected, and the previous shortcuts stay active.

### Screen Assist settings

| Setting | What it controls |
| --- | --- |
| **Open Screen Assist / Exit Screen Assist** | Enters or leaves the full-display Screen Assist overlay. |
| **Test capture** | Captures the primary display once and reports the PNG frame size; does not call OpenAI. |
| **Capture & solve shortcut** | Global shortcut for a fresh capture and answer (default `Ctrl + Shift + Q`). |
| **Capture frame shortcut** | Global shortcut for refreshing the captured frame without calling the vision model (default `Ctrl + Shift + W`). |
| **Toggle Screen Assist shortcut** | Global shortcut for switching between Screen Assist and notes mode (default `Ctrl + Shift + 1`). |
| **Toggle screen loop shortcut** | Global shortcut for starting or stopping the screen loop (default `Ctrl + Shift + L`). |
| **Capture rate** | How often the screen loop captures the display: every 2 seconds (0.5 fps), every second (1 fps, default), every 0.5 seconds (2 fps), or every 0.25 seconds (4 fps). |
| **JPEG quality** | JPEG quality for the image sent to OpenAI, from 30 to 90 (default 70). Captures are scaled to at most 1600 px on the long edge. |
| **Change threshold** | Maximum 64-bit difference-hash distance that still counts as an unchanged frame, from 0 to 32 (default 6). |
| **Show drag handle** | Adds a 24×24 drag handle to the answer card so it can be pinned instead of following the cursor (on by default). |
| **Vision model** | OpenAI multimodal model used for Screen Assist answers (default `gpt-4o-mini`). |
| **Image detail** | OpenAI image detail hint: `low` (default), `high`, or `auto`. |
| **Max answer tokens** | Upper bound on answer tokens returned by the vision model, from 50 to 1000 (default 300). |
| **Vision prompt** | System instruction sent with each captured frame. **Reset default** restores the built-in prompt. |

### Privacy for Screen Assist

- Captures run locally on your PC. Captured frames and answers are kept in memory while Screen Assist is active and are not written under `~/.echonotes/`.
- During **Solve** and **Loop**, the captured JPEG, the vision prompt, and your OpenAI API key (plus the selected vision model and image detail from the Screen Assist tab) are sent to OpenAI to produce the answer. **Test capture** and **Capture** do not call OpenAI.
- **Capture protection** on the Overlay tab also applies to the Screen Assist overlay. When capture protection is off, the overlay hides itself briefly while each capture is taken so it does not appear in its own frame.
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
- **Screen Assist** (`src-tauri/src/capture.rs`, `vision.rs`): captures the primary display, encodes a downscaled JPEG (or PNG for Test capture), computes a 64-bit difference hash for the screen loop, and streams vision answers from OpenAI using the shared chat-completions client.
- **Storage** (`src-tauri/src/session.rs`, `config.rs`): sessions are appended to `~/.echonotes/sessions/<id>.jsonl` as they are recorded; exports are written to `~/.echonotes/exports/<id>.md`. Screen Assist frames and answers are kept in memory only.

## Privacy and data

All application data stays under `~/.echonotes/` on your PC:

| Path | Contents |
| --- | --- |
| `~/.echonotes/config.json` | Settings, including API keys stored in plain text. Treat this file like a password. |
| `~/.echonotes/sessions/<id>.jsonl` | Transcript lines and notes for each session. |
| `~/.echonotes/exports/<id>.md` | Markdown exports, written when you export or when auto-export is enabled. |

Network traffic only goes to:

- **Deepgram** — while recording, and only the audio segments that pass the VAD gate.
- **OpenAI** — when generating notes (transcript text plus your notes prompt) and when Screen Assist answers a capture (captured JPEG, your vision prompt, and your OpenAI API key).

Screen Assist capture and encoding run entirely on your machine. The VAD model and screen-capture exclusion feature also run locally.

## Notes on audio capture and capture protection

- Echo Notes captures **system audio playback**, not microphone input. If nothing is audible on the selected output device, there is nothing to transcribe.
- With **System default output**, Echo Notes follows the current default playback device, including when it changes mid-recording. If you pin a specific device and it is disconnected, the app reports an error and you need to pick another output.
- Protected content (for example some DRM audio) may be silent to loopback capture.
- **Hide overlay from screen capture** uses `SetWindowDisplayAffinity` with `WDA_EXCLUDEFROMCAPTURE` (supported on Windows 10 version 2004 and later) and falls back to `WDA_MONITOR` on older builds. Some third-party capture tools may still capture protected windows or may show a black rectangle where the overlay is.
- Screen Assist uses the same capture protection setting for its full-display overlay and hides the overlay briefly while each capture is taken.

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

To check primary-display capture and JPEG encoding locally on Windows, run:

```powershell
./src-tauri/target/release/echonotes.exe --selftest --screen
```

It prints `SELFTEST_SCREEN_OK width=<w> height=<h> jpeg_bytes=<n> hash=<n>` and exits `0` on success, or prints `SELFTEST_SCREEN_FAIL <reason>` and exits `1`. The GitHub Actions workflow runs the same selftest after building the NSIS installer.

## Project structure

```
echo-notes/
├── .github/workflows/windows-build.yml   # CI: builds the Windows NSIS installer
├── scripts/
│   ├── fetch-resources.ps1               # downloads VAD model + ONNX Runtime (verified)
│   └── generate-icons.py                 # regenerates app icons
├── src/                                  # React + TypeScript frontend
│   ├── components/                       # control window tabs, overlays, shared UI
│   │   ├── ScreenOverlay.tsx             # full-display Screen Assist overlay
│   │   ├── OverlayWindow.tsx             # notes overlay / Screen Assist switch
│   │   └── control/ScreenTab.tsx         # Screen Assist settings tab
│   ├── hooks/useAppEvents.ts             # event subscriptions + startup hydration
│   ├── lib/                              # formatting, clipboard, Tauri helpers
│   ├── api.ts / types.ts                 # typed Tauri command wrappers
│   └── store.ts                          # Zustand app state
└── src-tauri/                            # Rust backend
    ├── src/
    │   ├── audio/                        # WASAPI loopback capture and resampling
    │   ├── capture.rs                    # primary-display capture + JPEG/dhash
    │   ├── vision.rs                     # streaming Screen Assist vision answers
    │   ├── vad.rs                        # Silero VAD + speech gate
    │   ├── stt.rs                        # Deepgram WebSocket client
    │   ├── llm.rs                        # shared OpenAI streaming client
    │   ├── pipeline.rs                   # recording lifecycle and overlay control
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
- **Screen Assist asks for an OpenAI API key** — Add or replace the OpenAI key on the General tab and save, then press **Solve** again. Capture and Test capture still work without a key.
- **The screen loop does not update the answer** — The loop only asks the vision model when the 64-bit difference hash changes beyond the **Change threshold**. Lower the threshold on the Screen Assist tab, or press **Solve** to force a fresh answer.
- **Screen Assist capture fails** — Screen Assist captures the primary display only. Make sure the primary display is active and not locked, then try **Test capture** on the Screen Assist tab.
