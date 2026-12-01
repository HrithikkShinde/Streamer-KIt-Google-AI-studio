# Streamer Kit

All-in-one lightweight Windows 10/11 studio utility for streamers — built with **Tauri v2 + React/TypeScript + Rust** (~100 MB RAM).

Replace heavy multi-app stacks (Sonar, Wave Link, external chat overlays, and media widgets) with a single fast desktop app.

---

## Features

- **AI Mic Filter:** 48 kHz `DeepFilterNet3` + `RNNoise` Lite mode, time-aligned `Hush AVX2` primary-speaker isolation, `<120 Hz` transient shock-mount, `1.35 kHz` phase-exact de-clicker, 10-band Parametric EQ, SM7B warmth, `dbx-902` de-esser, speech-gated LUFS auto-leveler, and optional `80%` hardware USB mic volume lock.
- **Wave Link-Style Audio Router:** Per-app Windows 11 audio capture (`Game`, `Voice Chat`, `Music`, `Browser`) with independent **You** (headset) and **Stream** mixes, VOD Split exclusion (keep copyright music out of VODs), Voice Auto-Ducking, and Stream Privacy Shield.
- **Single-Monitor Smart Ghost HUD & Multi-Chat:** Unified **Twitch + YouTube Horizontal + YouTube Vertical (Shorts) + Kick** chat rendered in a click-through HUD hidden from Display Capture (`WDA_EXCLUDEFROMCAPTURE`), with auto-fade, cursor-hover auto-dodge, 7TV/BTTV emotes, spam/bot/link/keyword blocking, and headphone-only chimes + Whisper TTS.
- **Now-Playing Overlay:** Native Windows media capture for Spotify & YouTube Music with 3 OBS/Meld Studio widget themes (`Glass Card`, `Compact Pill`, `Spinning Vinyl`).
- **One-Click Streamer Mode + Discord Sync (`Alt+S`):** Toggle Streamer Mode from the top bar or hotkey to automatically sync Discord Streamer Mode (and optionally auto-detect OBS / Meld Studio).
- **Built-in Updater & Rollback:** One-click updates with SHA-256 verification and quick rollback to the previous 2 releases directly from **App Settings**.

---

## Quick Start for New Users (5 Minutes)

> Looking for a full walkthrough of every tab, OBS/Meld Studio setup, Discord Sync, and troubleshooting? Read the **[Complete User Guide](docs/USER_GUIDE.md)**.

### 1. Download Streamer Kit
Go to the **[GitHub Releases](https://github.com/HrithikkShinde/streamer-kit-plus/releases)** page and download the file that fits you:

| File | Recommended For | Notes |
| --- | --- | --- |
| **`StreamerKit-Setup-x.x.x.exe`** *(Recommended)* | Most users | Full Windows installer (Start Menu shortcut, clean uninstall, automatic in-app updates & rollback). |
| **`StreamerKit.exe`** | Advanced / portable users | Standalone portable `.exe` with no installer. You must install a virtual audio cable manually below. |

### 2. Install a Virtual Audio Cable
To send your cleaned AI Mic audio to Discord, OBS, Meld Studio, or games, install **VB-Audio Virtual Cable** (free):

- Download and install: **[https://vb-audio.com/Cable/](https://vb-audio.com/Cable/)**
- Reboot Windows if prompted so Windows registers **CABLE Input** and **CABLE Output**.

*(Note: The bundled virtual driver inside the installer is currently experimental/bugged on some systems — we recommend installing VB-Audio Virtual Cable above and selecting `CABLE Input (VB-Audio Virtual Cable)` as your AI Mic output.)*

### 3. Set Up Your AI Mic Filter
1. Open **Streamer Kit** and stay on the **AI Mic Filter** tab.
2. **Input:** Select your physical microphone (e.g., USB condenser/dynamic mic).
3. **Output:** Select **`CABLE Input (VB-Audio Virtual Cable)`**.
4. Pick a preset (e.g., **Broadcast Low Pitch**, **Clarity High Pitch**, or **Flat**) and click **Start AI Mic**.
5. Click **Record Test** -> speak for a few seconds -> **Stop & Play** to hear your processed voice in your headphones.
6. In **Discord / OBS / Meld Studio / In-Game Voice**, set your Microphone Input device to **`CABLE Output (VB-Audio Virtual Cable)`**.

### 4. Connect Audio Router, Chat & Overlays to OBS / Meld Studio
- **Audio Router (Tab 2):** Click **`+ App`** under `Game`, `Voice Chat`, `Music`, or `Browser` to route individual apps. Send the Stream Mix to OBS/Meld using either a second virtual cable or the built-in Browser Source audio URLs:
  - Live Stream Mix: `http://127.0.0.1:17890/overlay/stream-audio`
  - VOD Track (excludes VOD-muted strips like Music): `http://127.0.0.1:17890/overlay/vod-audio`
- **Stream Chat (Tab 3):** Enter your Twitch username, YouTube Live/Shorts URL, or Kick channel and click **Connect**. Press **`Alt+G`** to show your private single-monitor Ghost HUD, or add `http://127.0.0.1:17890/overlay/chat` as a Browser Source in OBS/Meld.
- **Now Playing (Tab 4):** Play a track in Spotify or YouTube Music, pick a theme, and add `http://127.0.0.1:17890/overlay/now-playing` as a Browser Source in OBS/Meld.
- **Discord Streamer Mode:** Go to **App Settings -> Streamer Mode & Discord Auto-Sync** to bind the hotkey once (takes 15 seconds), then click **Streamer Mode** in the top bar or press **`Alt+S`** anytime you go live.

---

## Global Hotkeys (Anti-Cheat Safe)

These work system-wide even while tabbed into fullscreen games:

| Hotkey | Action |
| --- | --- |
| **`Alt + M`** | Instant Panic / Cough Mute (plays a private headphone beep) |
| **`Alt + S`** | Toggle Streamer Mode & sync Discord Streamer Mode |
| **`Alt + G`** | Show / Hide the Smart Ghost Chat HUD |
| **`Alt + L`** | Unlock / Lock Ghost HUD to drag & reposition it |
| **`Alt + C`** | 10-second Chat History Peek |

---

## Screenshots

### AI Mic Filter & Broadcast Studio Polish
![AI Mic Filter Top](docs/screenshots/ai-mic-top.jpg)
![AI Mic DSP & Gate](docs/screenshots/ai-mic-dsp.png)

### Wave Link-Style Audio Router
![Audio Router](docs/screenshots/audio-router.png)

### Single-Monitor Smart Ghost HUD & Stream Chat
![Stream Chat](docs/screenshots/stream-chat.png)

---

## Documentation

- **[Complete New User Guide (`docs/USER_GUIDE.md`)](docs/USER_GUIDE.md)** — Detailed walkthrough of every tab, OBS/Meld Studio setup, Discord Streamer Mode binding, latency troubleshooting, and updates/rollback.

---

## Building from Source (Developers)

**Prerequisites:** Node.js 20+, Rust (stable MSVC toolchain on Windows), and Inno Setup 6 (optional, for the installer).

```powershell
# Install frontend dependencies
npm install

# Run in Tauri dev mode
npm run tauri dev

# Run frontend tests & linter
npm test
npm run lint

# Build portable EXE + Windows Setup installer
.\installer\build_installer.ps1
```
