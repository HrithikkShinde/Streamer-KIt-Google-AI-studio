# Streamer Kit

All-in-one lightweight Windows 11 studio utility built with **Tauri v2 + React/TypeScript + Rust** (~100 MB RAM).

## Features
- **AI Mic Filter:** 48 kHz `DeepFilterNet3` + time-aligned `Hush AVX2` & `RNNoise` sidechains, `<120 Hz` transient shock-mount, `1.35 kHz` phase-exact de-clicker, 10-band Sonar Parametric EQ, SM7B warmth, `dbx-902` de-esser, speech-gated LUFS auto-leveler, and `80%` hardware USB mic volume lock.
- **Wave Link-Style Audio Router:** Strict manual `+ App` opt-in per-app Windows 11 loopback capture (`Game`, `Voice Chat`, `Music`, `Browser`), `Stream Audio (Streamer Kit)` virtual cable + WebAudio OBS/Meld endpoints, and Voice Auto-Ducking.
- **Single-Monitor Smart Ghost HUD & Multi-Chat:** Unified **Twitch + YouTube Horizontal + YouTube Vertical (Shorts) + Kick** chat with `WDA_EXCLUDEFROMCAPTURE` (invisible to Meld/OBS Display Capture), auto-fade (`5s–60s` or custom), cursor-hover auto-dodge, 7TV/BTTV emotes, spam/bot/link/keyword blocking, and headphone-only chimes + Whisper TTS.
- **Now-Playing Overlay:** Native Windows GSMTC capture for Spotify & YouTube Music with 3 Meld/OBS widget themes (`Glass Card`, `Compact Pill`, `Spinning Vinyl`).
- **Global In-Game Hotkeys (Anti-Cheat Safe):** `Alt+G` Show/Hide HUD · `Alt+L` Move/Lock HUD · `Alt+C` 10s History Peek · `Alt+M` Instant Panic/Cough Mute.

## Screenshots

### AI Mic Filter & Broadcast Studio Polish
![AI Mic Filter Top](docs/screenshots/ai-mic-top.jpg)
![AI Mic DSP & Gate](docs/screenshots/ai-mic-dsp.png)

### Wave Link-Style Audio Router
![Audio Router](docs/screenshots/audio-router.png)

### Single-Monitor Smart Ghost HUD & Stream Chat
![Stream Chat](docs/screenshots/stream-chat.png)

## Build & Installer
```powershell
# Portable + Installer build
.\installer\build_installer.ps1
```
## Please install this virual cable and use it as output - the current one that the installer installs is bugged
https://vb-audio.com/Cable/
