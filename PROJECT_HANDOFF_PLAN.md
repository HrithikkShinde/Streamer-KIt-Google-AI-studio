# Streamer Kit — Portable Project Summary & Implementation Plan

All-in-one portable Windows 11 desktop application (**Tauri v2 + React/TypeScript + Tailwind + Pure Rust DSP/WASAPI**) replacing multiple heavyweight streamer utilities with a single portable executable (`StreamerKit.exe` + `WebView2Loader.dll`).

---

## 1. Architecture & Completed Modules

### Phase 1: Sonar-Grade AI Microphone Engine (`src-tauri/src/mic/`)
- **Hardware Volume Guard (`src-tauri/src/settings/mod.rs`)**: Locks the physical USB condenser microphone (`Microphone (USB PnP Audio Device)`) at `80%` scalar volume via Windows `IAudioEndpointVolume` so Windows/apps never overdrive the analog capsule, without touching virtual cables.
- **Dedicated Real-Time DSP Thread (`src-tauri/src/mic/mod.rs`)**:
  - **Stage 0 (Smooth $C^1$ Vowel-Aware De-Clicker)**: Detects sub-millisecond `> 2.8 kHz` mechanical switch/mouse transients (including during active `< 650 Hz` vowels where a single vocal tract cannot simultaneously produce unvoiced click impulses) and smoothly attenuates the transient spike prior to STFT analysis with zero step discontinuities.
  - **Stage 1 (Native 48 kHz `DeepFilterNet3` + Time-Aligned `Hush AVX2` & `RNNoise` Sidechain)**: Single-STFT 48 kHz neural enhancement (`max_db = 200` so suppression stays active during continuous speech, subtle `pf_beta = 0.02` for zero musical-noise static) paired with 30 ms sample-aligned `Hush` + `RNNoise` speech/SNR confidence.
  - **Stage 2–3 (24 dB/oct Low-Cut HPF + Close-Mic Proximity Voice Lock)**: Auto-calibrates to your near-field speaking peak (`near_voice_peak_db` in `180–2600 Hz`) and runs a fast inter-syllable downward expander (`~17.5 dB` below your close-mic voice) so distant voices/clatter from other rooms and desk clicks are suppressed even in the micro-gaps between words while speaking continuously.
  - **Stage 4–9**: Optional static SM7B voicing, 10-Band Direct-Form I Parametric EQ (13 SteelSeries Sonar presets + custom presets), speech-gated Optical Compressor, split-band dbx-902 relative De-Esser, and `-1.0 dBTP` lookahead true-peak limiter, routed into `CABLE Input (VB-Audio Virtual Cable)`.

### Phase 2: Wave Link-Style Stream Audio Router (`src-tauri/src/router/`)
- **Strict Manual Opt-In Routing**: Only apps explicitly added via **`+ App`** (`Game`, `Voice Chat`, `Music`, `Browser`) are captured via Windows 11 native `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK` (`loopback.rs`). Unassigned apps stay 100% private in headphones.
- **Full Windows 11 Process Discovery**: Uses `PROCESS_QUERY_LIMITED_INFORMATION` + `QueryFullProcessImageNameW` across all active `eRender` endpoints plus `EnumWindows` (including `ApplicationFrameHost.exe` UWP/MSIX child unwrapping) so Chrome, Spotify, WhatsApp, Discord, Overwolf, and games appear immediately.
- **Bundled & Pre-Named Stream Virtual Cable (`drivers/`)**: Includes `drivers/stream-cable/HiFiCableAsioBridgeSetup.exe` + `drivers/install_stream_driver.ps1` to silently install and rename the stream cable to **`Stream Audio (Streamer Kit)`** for Meld Studio / OBS, alongside zero-install WebAudio endpoints (`/overlay/stream-audio`, `/overlay/vod-audio`, `/overlay/music-audio`) and Voice Auto-Ducking.

### Phase 3 & 4: Overlays & System Integration (`src-tauri/src/chat/`, `media/`, `server/`)
- **Single-Monitor Smart Ghost HUD & Private Whisper TTS (`src/components/ChatPanel.tsx`, `src/components/ChatOverlayWindow.tsx`, `src/utils/chatAudio.ts`)**:
  - **Stream-Invisible Capture Exclusion (`WDA_EXCLUDEFROMCAPTURE`)**: Visible on the streamer's monitor while 100% invisible to Meld Studio, OBS Display Capture, and Discord screen-shares.
  - **Auto-Fade ("Wake on New Message") & Cursor-Proximity Auto-Dodge**: Fades to `0%` when chat is quiet, drops to `8%` opacity when the mouse hovers over the locked HUD, and supports anti-cheat-safe OS global hotkeys (`Alt+G` Show/Hide, `Alt+L` Lock Click-Through, `Alt+C` Peek History for 10s without stealing focus).
  - **Private Headphone Audio Cues & Whisper TTS**: Subtle ear-candy chimes and optional speech readouts routed strictly to Default Headphones (never heard on `Stream Audio (Streamer Kit)`).
  - **Unified 4-Platform Chat**: Twitch IRC + Kick Pusher + YouTube Horizontal & YouTube Vertical (Shorts) Innertube live chat (including `@Handle` live resolution & SuperChat badges), auto-saved in `streamer_kit_chat.json`.
- **Now-Playing Overlay (`src/components/MusicPanel.tsx`)**: Windows `GlobalSystemMediaTransportControlsSessionManager` reader for Spotify & YouTube Music served at `http://127.0.0.1:17890/overlay/now-playing`.
- **System Tray & Startup (`src-tauri/src/lib.rs`)**: Minimize/close to Windows tray (hiding taskbar icon) and optional Windows startup launch.

---

## 2. How to Build & Continue on Another Windows 11 PC

### Prerequisites on the New PC
1. **Node.js LTS** (`v20+`)
2. **Rust (`rustup`)** with `stable-x86_64-pc-windows-gnu` + **WinLibs MinGW-w64** (`winget install BrechtSanders.WinLibs.POSIX.UCRT`) — or MSVC Build Tools if you remove `src-tauri/rust-toolchain.toml`.
3. **Audio Drivers**:
   - **Mic Cable**: VB-CABLE (`CABLE Input / CABLE Output`) for AI Mic output.
   - **Stream Cable**: Click **Install Stream Audio Driver** inside the Audio Router tab (runs `drivers/install_stream_driver.ps1`).

### Build Commands (PowerShell)
```powershell
# 1. Install frontend dependencies & build UI
npm.cmd install
npm.cmd run build

# 2. Build Rust/Tauri binary (use a path without spaces for CARGO_TARGET_DIR with MinGW windres)
$env:CARGO_TARGET_DIR = "D:\streamer-kit-target"
Set-Location src-tauri
cargo build --release --features custom-protocol

# 3. Copy portable exe next to WebView2Loader.dll in project root
Copy-Item "D:\streamer-kit-target\release\streamer-kit.exe" "..\StreamerKit.exe" -Force
```

---

## 3. Remaining Roadmap
1. **Phase 1 & 2 Live Verification**: Verify continuous-speech AI Mic Proximity Voice Lock + Meld Studio `Stream Audio (Streamer Kit)` routing under full streaming load.
2. **Phase 3 (Stream Chat Polish)**: Live test `Twitch`, `Kick`, `YT-H`, and `YT-V` simultaneous chat ingestion, badge rendering, sound cooldowns, and custom overlay styling in Meld Studio.
3. **Phase 4 (Now-Playing Widget Polish)**: Test Spotify & YouTube Music artwork transitions, theme customization, and Meld Browser Layer sizing.
4. **Phase 5 (Single-Click Windows Installer)**: Bundle `StreamerKit.exe` (`--release`), `WebView2Loader.dll`, VB-CABLE, and `drivers/install_stream_driver.ps1` into a single NSIS/InnoSetup installer so any streamer gets pre-named `AI Mic` + `Stream Audio (Streamer Kit)` out of the box.
