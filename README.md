<div align="center">

# Streamer Kit

**The lightweight, all-in-one Windows 10/11 audio, chat & overlay studio for streamers — built in Rust + Tauri v2 (~100 MB RAM).**

Replace heavy multi-app stacks (SteelSeries Sonar, Elgato Wave Link, NVIDIA Broadcast, third-party chat overlays, and music widgets) with one fast, privacy-first desktop app that stays out of your game's FPS.

[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D6?style=flat-square&logo=windows)](https://github.com/HrithikkShinde/streamer-kit-plus/releases)
[![Stack](https://img.shields.io/badge/Built%20With-Rust%20%2B%20Tauri%20v2%20%2B%20React-5b6ef5?style=flat-square)](#architecture--tech-stack)
[![RAM](https://img.shields.io/badge/Footprint-~100%20MB%20RAM-10b981?style=flat-square)](#why-streamer-kit)
[![Latest Release](https://img.shields.io/github/v/release/HrithikkShinde/streamer-kit-plus?style=flat-square&label=Download&color=6366f1)](https://github.com/HrithikkShinde/streamer-kit-plus/releases)

[Quick Start (5 Min)](#quick-start-5-minutes) · [Feature Breakdown & Use Cases](#every-feature-explained-problem--solution) · [Global Hotkeys](#global-hotkeys-anti-cheat-safe) · [Complete User Guide](docs/USER_GUIDE.md) · [Build from Source](#building-from-source-developers)

</div>

---

## Why Streamer Kit?

Most streamers end up juggling **4 to 6 background apps** just to get clean audio and readable chat — burning 1–2 GB of RAM, fighting sample-rate glitches, and losing frames mid-match.

| Everyday Streamer Problem | How Streamer Kit Solves It |
| --- | --- |
| **Loud PC fans, room echo, keyboard clicks, or thin USB mic sound** | Real-time 48 kHz **AI Mic Filter** (`DeepFilterNet3` + `RNNoise` Lite + Broadcast Polish + 10-Band EQ + Live Sidetone Monitor) |
| **Windows / Discord randomly cranking your USB mic gain to 100%** | Built-in **Hardware Mic Volume Guard** locks your physical mic to its 80% sweet spot automatically |
| **Hearing Spotify loudly while keeping it quiet on stream (and off Twitch VODs)** | **Dual-Mix Audio Router** with independent **You** vs. **Stream** faders, **VOD Split**, and **Voice Auto-Ducking** |
| **Sensitive IEMs / boosted motherboard audio making Discord Go Live streams whisper-quiet** | **Discord IEM Headphone Pad** attenuates your hardware DAC in dB while keeping shared apps at 100% for friends |
| **Missing chat on a single monitor (or leaking private chat on Display Capture)** | **Smart Ghost HUD** (`WDA_EXCLUDEFROMCAPTURE`) merges Twitch + YouTube + Shorts + Kick with click-through & hover-dodge |
| **Showing Spotify / YouTube Music on stream without API keys or browser plugins** | **Now Playing Overlay** reads Windows media directly with 3 plug-and-play OBS/Meld Studio widget themes |
| **Forgetting to flip Discord Streamer Mode or hide sensitive notifications before going live** | **One-Click Streamer Mode (`Alt+S`)** syncs Discord Streamer Mode, AI Mic, and capture-hidden HUD protection |

---

## Every Feature Explained (Problem → Solution)

### 1. AI Mic Filter, Broadcast Polish & Live Sidetone Monitor

![AI Mic Filter Top, Live Monitor, Broadcast Polish & EQ](docs/screenshots/ai-mic-filter.png)

> **The Problem:** Budget USB microphones pick up ceiling fans, AC hum, mechanical keyboard clacks, table bumps, harsh `"S"` sibilance, and uneven volume when you lean back or get hyped. Meanwhile, GPU-heavy noise cancellers steal gaming performance, and testing your mic usually forces you into annoying record-and-replay loops.
>
> **How Streamer Kit Solves It:** Runs a dedicated, real-time **48 kHz Rust DSP audio pipeline** on the CPU with tight WASAPI buffers, feeding your cleaned voice straight into a virtual cable for Discord, OBS, Meld Studio, and in-game voice chat.

![Clearcast AI, Hush Primary-Speaker Lock, Lookahead Gate & Optical Compressor](docs/screenshots/ai-mic-dsp.png)

#### What each tool inside AI Mic Filter does & when to use it

| Control | Problem It Solves | Best Use Case |
| --- | --- | --- |
| **Clearcast AI (`Studio` vs `Lite`)** | Constant background noise (AC, PC fans, street traffic, room chatter). | Use **Studio (`DeepFilterNet3 48 kHz`)** for cleanest studio vocal isolation; switch to **Lite (`RNNoise 10 ms`)** for ultra-low latency competitive FPS or older CPUs. |
| **Hush Primary-Speaker Lock** | Background voices, snoring, heavy breathing, or sharp keyboard switches opening your noise gate. | Keep enabled with **5 ms Lookahead Expander/Gate** so your voice opens smoothly without clipping the start or end of words. |
| **Sub-Rumble Low-Cut (80 Hz) & De-Clicker** | Desk knocks, boom-arm thumps, and sharp mechanical switch clicks. | Always keep **24 dB Sub-Rumble Low-Cut** ON; transient shock-mount + `1.35 kHz` phase-exact de-clicker work automatically in the background. |
| **SM7B Capsule & Warmth** | Thin, tinny, or overly bright condenser/headset microphones. | Dial `30%–50%` to add warm podcast chest tone, cut `380 Hz` boxiness, and smooth harsh highs. |
| **dbx-902 Split-Band De-Esser** | Piercing `"S"`, `"SH"`, and `"T"` sounds that fatigue viewers' ears. | Set `40%–55%` to tame harsh sibilance cleanly whether whispering or shouting. |
| **Gentle LUFS Auto-Leveler** | Volume swings when you lean away from the mic or shout during a clutch. | Target `-18` to `-16 LUFS` — speech-gated BS.1770 leveling holds gain frozen during pauses so room noise is never boosted. |
| **10-Band Parametric EQ & Presets** | Customizing tone to fit your exact voice and mic capsule. | Start with built-in Sonar-style presets (**Broadcast**, **Clarity**, **Deep Warm**, **Flat**), drag curve nodes live, and save custom presets. |
| **Live Monitor (`Hear Myself`)** | Guessing how EQ or gate tweaks actually sound without recording test clips over and over. | Toggle **Hear Myself** to hear your real-time processed voice directly in your headphones while dialing in presets. |
| **80% Hardware Mic Volume Guard** | Windows, Discord, or games silently resetting your USB mic level to `100%` (causing clipping). | Lock your physical mic to its **80% sweet spot** (or any target %) so external apps can never blow out your gain. |
| **Live Latency Bar & `Resync`** | Drift or hidden delay building up after Windows sleep/wake or headset swaps. | Watch exact `In + DSP + Algo + Out` latency in milliseconds; click **Resync** anytime to flush buffers cleanly without restarting. |

---

### 2. Wave Link-Style Dual-Mix Audio Router & VOD Split

![Audio Router Dual-Mix Console with VOD Split and Master Bus](docs/screenshots/audio-router.png)

> **The Problem:** You want loud footsteps in your headphones, quiet background music for yourself, louder music for chat, **zero copyrighted music saved to your Twitch VOD**, and a panic button if a private video or DM sound plays — without paying for hardware mixers or messing up every app on your PC.
>
> **How Streamer Kit Solves It:** Uses native Windows 11 per-process WASAPI loopback capture with **strict manual opt-in** (it never touches apps you didn't assign). Each of the 4 channels (**Game**, **Voice Chat**, **Music**, **Browser**) gives you two completely independent faders: **YOU** (headphones) and **STREAM** (OBS / Meld Studio).

#### What each tool inside Audio Router does & when to use it

| Control | Problem It Solves | Best Use Case |
| --- | --- | --- |
| **`+ App` Manual Assignment** | Auto-routing mixers hijacking system sounds or breaking apps you didn't want touched. | Click **`+ App`** on `Game`, `Voice Chat`, `Music`, or `Browser` to explicitly attach running apps like VALORANT, Discord, Spotify, or Chrome. |
| **Independent `YOU` vs `STREAM` Faders** | Viewers complaining game audio is too loud while you need footsteps high (or vice versa). | Keep **Music** at `35%` for stream and `55%` for you, or mute a strip at `0%` in your ears while stream still hears it cleanly. |
| **VOD Split (`Saved in VOD` / `Excluded from VOD`)** | DMCA strikes or muted Twitch VODs caused by playing Spotify/YouTube Music live. | Toggle **Music** to **Excluded from VOD** and route `/overlay/vod-audio` to your OBS Twitch VOD track — live viewers hear the music, VODs stay clean. |
| **Auto-Duck Music** | Music overpowering your voice whenever you talk to chat. | Keep **Auto-Duck Music: ON** on the Master Bus to automatically dip music by `-8 dB` whenever your AI Mic detects speech. |
| **`Hear Stream` Preview** | Not knowing what your audience's mix actually sounds like. | Click **Hear Stream** to temporarily listen to your exact Stream Mix in your headphones. |
| **`Privacy Mute` (Privacy Shield)** | Accidentally leaking private audio, DMs, or browser tabs on stream. | One click instantly silences all routed desktop audio on stream while keeping your headphones untouched. |
| **Browser Source Audio OR Virtual Cable** | Struggling with extra virtual cables in OBS / Meld Studio. | Send audio via zero-driver Browser Sources (`stream-audio` & `vod-audio`), a dedicated second virtual cable, or 1-click OBS WebSocket sync. |

---

### 3. Discord Go Live — IEM Headphone Pad (Hardware DAC Pad)

![Discord Stream IEM Headphone Pad showing problem explanation and active attenuation](docs/screenshots/discord-iem-pad.png)

> **The Problem:** Sensitive IEMs (In-Ear Monitors) or high-gain motherboard headphone amps are painfully loud at normal Windows volumes. If you turn your browser/app down to `10%–20%` so your ears are comfortable, **Discord Go Live captures audio *after* per-app volume** — so your friends watching your Discord stream hear a whisper-quiet stream. Turn the browser up for them, and it blasts your ears.
>
> **How Streamer Kit Solves It:** Exploits the exact Windows audio signal chain:
>
> `1. Shared App locked at 100%` → `2. Discord Go Live captures full loudness` → `3. Hardware Headphone DAC lowered in dB (-18 dB) for your ears`
>
> Because Discord captures *before* the physical Windows endpoint DAC (`IAudioEndpointVolume`), lowering your headphone output directly in decibels keeps your IEMs comfortable while your friends hear **100% full, crisp browser/game audio** — and non-shared strips like **Voice Chat** automatically rebalance upward so your friends' voices stay clear.

#### Built-in Ear-Safety Protections
- **Never blasts your ears:** Always lowers the hardware DAC *before* lifting app volume when turning ON, and always lowers app volume *before* restoring normal DAC volume when turning OFF.
- **Zero permanent volume mess:** Saves your exact pre-pad dB baseline and automatically restores normal Windows headphone volume when you toggle it OFF or exit Streamer Kit (including clean crash-recovery protection).
- **Choose which strips stay at 100%:** Toggle **Browser**, **Game**, or **Music** depending on what you are screen-sharing in Discord.

---

### 4. Single-Monitor Smart Ghost Chat HUD & Multi-Platform Chat

![Stream Chat and Single-Monitor Smart Ghost HUD](docs/screenshots/stream-chat.png)

> **The Problem:** Streaming on one monitor usually forces you to Alt-Tab out of fullscreen games to read chat, squint at your phone, or use overlays that show up on Display Capture and block your crosshair. Worse, multi-streaming to Twitch, YouTube Live, YouTube Vertical (Shorts), and Kick means watching 4 separate chat windows.
>
> **How Streamer Kit Solves It:** Aggregates **Twitch**, **YouTube Horizontal**, **YouTube Vertical (Shorts)**, and **Kick** into one unified feed and renders a transparent **Smart Ghost HUD** directly over your game that **only you can see**.

#### What each tool inside Stream Chat does & when to use it

| Control | Problem It Solves | Best Use Case |
| --- | --- | --- |
| **Invisible to OBS / Meld Capture** | Private HUD cluttering your viewers' stream when using Display Capture. | Protected with Windows `WDA_EXCLUDEFROMCAPTURE` so OBS and Meld capture clean gameplay while you see chat. |
| **Click-Through Lock (`Alt+L`) & Hover Auto-Dodge** | Accidentally clicking the chat box mid-gunfight or having text cover part of your screen. | Press `Alt+L` to position it once, then lock it — clicks pass straight into your game, and moving your cursor over chat fades it out of the way. |
| **Auto-Fade & History Peek (`Alt+C`)** | Static chat sitting on screen during quiet gameplay moments. | Messages fade away cleanly after `5s–60s`; tap `Alt+C` anytime for a 10-second peek at recent chat. |
| **Wake-Up Chimes & Whisper TTS** | Missing a viewer message after 10 minutes of quiet chat during intense matches. | **Wake-Up mode** plays a gentle private chime only after 20s+ of silence or on `@mentions`/SuperChats; **Whisper TTS** can quietly read messages in your headphones. |
| **7TV / BTTV Emotes & Moderation Filters** | Spam bots, `!commands`, scam links, and ALL-CAPS flooding your screen. | Automatically renders 7TV/BTTV emotes and filters known bots (`Nightbot`, `StreamElements`), `!commands`, links, caps, and custom blocked words/users. |
| **On-Stream OBS/Meld Chat Overlay** | Wanting a clean merged multi-platform chat visible to viewers too. | Add `http://127.0.0.1:17890/overlay/chat` as a Browser Source in OBS or Meld Studio. |

---

### 5. Now Playing Overlay (Spotify & YouTube Music)

![Now Playing Overlay with Glass Card, Compact Pill and Spinning Vinyl styles](docs/screenshots/now-playing.png)

> **The Problem:** Viewers constantly ask *"What song is this?"*, yet most stream music widgets require Spotify developer API keys, OAuth logins, browser extensions, or flaky third-party servers.
>
> **How Streamer Kit Solves It:** Reads track title, artist, album art, and live playback progress directly from **Windows Native Media Controls (GSMTC)** locally — zero logins, zero API keys, zero browser extensions.

#### Highlights
- **3 Built-in Widget Themes:** Switch live between **Glass Card**, **Compact Pill**, and **Spinning Vinyl** with instant preview.
- **Source Filtering:** Show **Music Only**, **Spotify**, **YouTube Music**, or **All Media Players** (so random YouTube tutorial tabs never hijack your song widget).
- **Clean On-Stream Controls:** Toggle **Auto-Hide When Paused**, **Progress Bar**, and **Platform Badge**, then paste `http://127.0.0.1:17890/overlay/now-playing` into OBS or Meld Studio (`420 × 125`).

---

### 6. Compact App Settings, Streamer Mode (`Alt+S`), Updates & Cloud Backup

![Compact App Settings showing Updates, Rollback, Streamer Mode Discord Sync, and Cloud Backup](docs/screenshots/app-settings.png)

> **The Problem:** Going live requires checking a mental list every time (Discord Streamer Mode, mic active, Ghost HUD hidden, tray behavior), updating indie desktop apps manually is tedious, and formatting Windows normally wipes all your EQ presets and mixer configs.
>
> **How Streamer Kit Solves It:** Packs everything into a clean, compact **App Settings** panel tucked into the bottom-left sidebar (which lights up green whenever an update is ready).

#### What's inside App Settings
- **Streamer Mode & Discord Auto-Sync (`Alt+S`):** One click (or `Alt+S`) flips Streamer Mode ON, activates AI Mic + capture-hidden Ghost HUD, and triggers Discord's built-in Streamer Mode via a 15-second **Auto-Fill (3s)** keybind bridge — plus optional **Auto-enable on Meld Studio or OBS**.
- **Built-in Updater & 2-Version Rollback:** Checks GitHub Releases, verifies official **SHA-256 checksums** automatically, shuts down audio cleanly before installing, and lets you roll back to the previous 2 releases in one click if needed.
- **System Tray & Single-Instance Startup:** Close-to-Tray, Minimize-to-Tray, Always-Hide-from-Taskbar, Start Minimized, and Windows Startup registration — clicking the shortcut again focuses the existing window instead of opening duplicates.
- **Full JSON Backup & Cloud Folder Auto-Sync:** Export/restore your entire setup (AI Mic presets, Audio Router strips, Chat filters, Now Playing style, App Settings) in one `.json` file, or point it at a Google Drive / OneDrive folder to auto-save on every clean exit.

---

## Quick Start (5 Minutes)

> Want a step-by-step walkthrough with OBS / Meld Studio tips and troubleshooting? Read the **[Complete User Guide](docs/USER_GUIDE.md)**.

### Step 1 — Download & Install
Download the latest release from **[GitHub Releases](https://github.com/HrithikkShinde/streamer-kit-plus/releases)**:

| Download | Best For | Details |
| --- | --- | --- |
| **`StreamerKit-Setup-x.x.x.exe`** *(Recommended)* | Most users | Full Windows installer with Start Menu shortcut, clean uninstall, and 1-click in-app updates & rollback. |
| **`StreamerKit.exe`** | Portable / testing | Standalone portable executable (install a virtual cable manually below). |

> **Windows SmartScreen note:** Because Streamer Kit is an open-source indie app without a paid EV certificate, Windows may show *"Windows protected your PC"*. Click **More info → Run anyway**.

### Step 2 — Install VB-Audio Virtual Cable (Free)
Windows apps hear your processed AI Mic through a virtual audio cable:
1. Download and install **[VB-Audio Virtual Cable](https://vb-audio.com/Cable/)** (`VBCABLE_Setup_x64.exe` as Administrator) and reboot Windows.
2. Keep your **Windows Default Output** set to your regular headphones/IEMs — do **not** set VB-Cable as your default speakers.

### Step 3 — Start Your AI Mic Filter
1. Open **Streamer Kit → AI Mic Filter**.
2. Set **In:** to your physical microphone and **Out:** to **`CABLE Input (VB-Audio Virtual Cable)`**.
3. Pick a preset, click **Start Mic**, and click **Hear Myself** to audition your processed voice live.
4. In **Discord / OBS / Meld Studio / Games**, select **`CABLE Output (VB-Audio Virtual Cable)`** as your microphone *(turn OFF Discord's Krisp/Noise Suppression so you don't double-process your voice)*.

### Step 4 — Connect Overlays & Audio Router to OBS / Meld Studio
All local overlays are served strictly on `127.0.0.1:17890` (never exposed to the internet):

| Overlay / Audio Feed | Local Browser Source URL | Recommended Use |
| --- | --- | --- |
| **Live Stream Audio Mix** | `http://127.0.0.1:17890/overlay/stream-audio` | OBS / Meld Browser Source (*Control audio via OBS* enabled) |
| **DMCA-Safe VOD Audio Track** | `http://127.0.0.1:17890/overlay/vod-audio` | Route to OBS Track 2 (Twitch VOD Track) — excludes VOD-muted strips |
| **Music-Only Audio Feed** | `http://127.0.0.1:17890/overlay/music-audio` | Optional standalone Music source |
| **Unified Multi-Platform Chat** | `http://127.0.0.1:17890/overlay/chat` | On-stream merged Twitch + YouTube + Kick chat overlay |
| **Now Playing Music Widget** | `http://127.0.0.1:17890/overlay/now-playing` | `420 × 125` Browser Source for Spotify / YouTube Music |

---

## Global Hotkeys (Anti-Cheat Safe)

Registered via native Windows hotkeys so they work reliably inside fullscreen games without injecting into game processes:

| Hotkey | Action |
| --- | --- |
| **`Alt + M`** | Instant Panic / Cough Mute for AI Mic (plays a private confirmation beep in your headphones) |
| **`Alt + S`** | Toggle Streamer Mode & sync Discord Streamer Mode |
| **`Alt + G`** | Show / Hide the Single-Monitor Smart Ghost Chat HUD |
| **`Alt + L`** | Unlock / Lock Ghost HUD to drag & resize it |
| **`Alt + C`** | 10-second Chat History Peek |

---

## Architecture & Tech Stack

- **Desktop Core:** Rust + Tauri v2 + native Win32 WASAPI (`windows` crate, `cpal`), lock-free/atomic telemetry, RAII COM & multimedia timer guards.
- **Real-Time Mic DSP:** 48 kHz `DeepFilterNet3` (`tract`) + `RNNoise` Lite, lookahead hysteresis expander/gate, 10-band biquad EQ, split-band `dbx-902` de-esser, BS.1770 LUFS auto-leveler, and hardware endpoint volume guard.
- **Audio Router:** Native Windows 11 Process Loopback (`AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`), per-app `ISimpleAudioVolume` dual-mix control, hardware `IAudioEndpointVolume` IEM pad, and `127.0.0.1:17890` Axum WebSocket/HTTP overlay server.
- **UI:** React 18 + TypeScript + Tailwind CSS with strict CSP, origin-validated local endpoints, and a full browser preview sandbox for rapid UI testing.

---

## Documentation

- **[Complete New User Guide (`docs/USER_GUIDE.md`)](docs/USER_GUIDE.md)** — Full step-by-step guide covering virtual cables, tuning your voice, OBS/Meld Studio setup, Discord IEM Pad, Discord Streamer Mode keybind setup, backups, and troubleshooting.

---

## Building from Source (Developers)

**Prerequisites:** Node.js 20+, Rust (stable MSVC toolchain on Windows), and Inno Setup 6 *(optional, for building the Windows Setup installer)*.

```powershell
# Install frontend dependencies
npm install

# Run desktop app in Tauri dev mode
npm run tauri dev

# Run frontend unit tests, TypeScript check & ESLint
npm test
npx tsc --noEmit
npm run lint

# Run Rust backend unit tests
cargo test --manifest-path src-tauri/Cargo.toml

# Build portable EXE + Windows Setup installer
.\installer\build_installer.ps1
```
