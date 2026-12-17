# Echo Notes

Echo Notes is a Windows desktop app that listens to the **system audio your PC plays** — calls, videos, streams, presentations — transcribes it live, and turns the transcript into structured notes.

It is built with **Tauri 2** (Rust backend, React + TypeScript frontend) and runs as a small control window plus an optional always-on-top overlay.

## Features

- **System audio capture (WASAPI loopback)** — records what your speakers or headphones are playing. It never opens a microphone.
- **Voice activity detection (Silero VAD)** — runs locally to skip silence before any audio leaves the machine.
- **Live transcription (Deepgram)** — streaming speech-to-text with interim captions and punctuation.
- **Streaming notes (OpenAI)** — after a recording stops, the transcript is summarized into Markdown notes (summary, key points, decisions, action items). Notes stream into the UI as they are written.
- **Floating overlay** — always-on-top panel with timer, audio level meter, live captions, and notes. Click-through by default; can be unlocked from the tray menu or its own Lock button.
- **Capture protection** — asks Windows to hide the overlay from screen shares and recordings.
- **Global shortcut** — start or stop recording from anywhere (default `Ctrl + Shift + E`), configurable in Settings.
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

The installer is not code-signed, so Windows SmartScreen may show an "Unknown publisher" warning. Choose **More info → Run anyway**.

## Using Echo Notes

1. **Add API keys** — on first launch the app opens on the **General** tab.
   - **Deepgram API key** (required for transcription): create one in the [Deepgram console](https://console.deepgram.com/).
   - **OpenAI API key** (optional, needed for notes): create one at [platform.openai.com](https://platform.openai.com/api-keys). The default model is `gpt-4o-mini`; you can change it on the General tab.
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
| **Overlay** | Click-through mode, capture protection, background opacity with live preview, and Show/Hide overlay buttons. |
| **Advanced** | Notes prompt, auto-export toggle, storage locations, app version, and Quit. |

### Overlay and tray

- **Click-through** is on by default, so clicks pass through the overlay to the app underneath. To move, resize, or click the overlay, enable **Allow Overlay Mouse Input** from the tray menu (or uncheck Click-through in the Overlay tab and save). When the overlay accepts mouse input, a **Lock** button appears in its header to turn click-through back on.
- While the overlay accepts mouse input and a recording is active, a **Stop** button is shown in the overlay header.
- **Closing the control window hides it to the tray.** Quit completely from the tray menu (**Quit Echo Notes**) or from **Advanced → Quit app…** in the control window.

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
- **Notes** (`src-tauri/src/llm.rs`): calls the OpenAI chat completions API with streaming enabled and renders chunks as Markdown.
- **Storage** (`src-tauri/src/session.rs`, `config.rs`): sessions are appended to `~/.echonotes/sessions/<id>.jsonl` as they are recorded; exports are written to `~/.echonotes/exports/<id>.md`.

## Privacy and data

All application data stays under `~/.echonotes/` on your PC:

| Path | Contents |
| --- | --- |
| `~/.echonotes/config.json` | Settings, including API keys stored in plain text. Treat this file like a password. |
| `~/.echonotes/sessions/<id>.jsonl` | Transcript lines and notes for each session. |
| `~/.echonotes/exports/<id>.md` | Markdown exports, written when you export or when auto-export is enabled. |

Network traffic only goes to:

- **Deepgram** — while recording, and only the audio segments that pass the VAD gate.
- **OpenAI** — only when generating notes, and only the transcript text plus your notes prompt.

The VAD model and screen-capture exclusion feature run entirely on your machine.

## Notes on audio capture and capture protection

- Echo Notes captures **system audio playback**, not microphone input. If nothing is audible on the selected output device, there is nothing to transcribe.
- With **System default output**, Echo Notes follows the current default playback device, including when it changes mid-recording. If you pin a specific device and it is disconnected, the app reports an error and you need to pick another output.
- Protected content (for example some DRM audio) may be silent to loopback capture.
- **Hide overlay from screen capture** uses `SetWindowDisplayAffinity` with `WDA_EXCLUDEFROMCAPTURE` (supported on Windows 10 version 2004 and later) and falls back to `WDA_MONITOR` on older builds. Some third-party capture tools may still capture protected windows or may show a black rectangle where the overlay is.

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

## Project structure

```
echo-notes/
├── .github/workflows/windows-build.yml   # CI: builds the Windows NSIS installer
├── scripts/
│   ├── fetch-resources.ps1               # downloads VAD model + ONNX Runtime (verified)
│   └── generate-icons.py                 # regenerates app icons
├── src/                                  # React + TypeScript frontend
│   ├── components/                       # control window tabs, overlay, shared UI
│   ├── hooks/useAppEvents.ts             # event subscriptions + startup hydration
│   ├── lib/                              # formatting, clipboard, Tauri helpers
│   ├── api.ts / types.ts                 # typed Tauri command wrappers
│   └── store.ts                          # Zustand app state
└── src-tauri/                            # Rust backend
    ├── src/
    │   ├── audio/                        # WASAPI loopback capture and resampling
    │   ├── vad.rs                        # Silero VAD + speech gate
    │   ├── stt.rs                        # Deepgram WebSocket client
    │   ├── llm.rs                        # OpenAI streaming notes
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
