import type { InvokeArgs } from "@tauri-apps/api/core";
import type { Event, EventCallback, UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppGlobalSettings,
  AppVersionInfo,
  AudioDeviceInfo,
  AudioRecoveryEvent,
  AvailableAppInfo,
  BotConfig,
  BotProcessResult,
  ChatConfig,
  ChatMessage,
  ChatOverlayState,
  ChatStatus,
  EqFilterBand,
  FlightCheckStatus,
  HwMicStatus,
  MediaConfig,
  MicDspSettings,
  MicMeterSnapshot,
  NowPlayingInfo,
  OutputCableOption,
  PersistedMicProfile,
  ReleaseEntry,
  RouterMeterSnapshot,
  RouterState,
  SonarMicPreset,
  StreamerModeStatus,
  StripConfig,
  TwitchAuthStatus,
  TwitchCategoryOption,
  TwitchChannelInfo,
  TwitchCustomReward,
  UpdateCheckResult,
  ViewerBalance,
  YouTubeAuthStatus,
  YouTubeBroadcastInfo,
} from "../types";
import {
  createDefaultBotConfig,
  DEFAULT_YOUTUBE_STATUS,
  SandboxBotEngine,
  validateBackupBundleJson,
} from "./botEngine";

const STORAGE_KEY_MIC = "streamer_kit_web_mic_v1";
const STORAGE_KEY_ROUTER = "streamer_kit_web_router_v1";
const STORAGE_KEY_CHAT = "streamer_kit_web_chat_v1";
const STORAGE_KEY_MEDIA = "streamer_kit_web_media_v1";
const STORAGE_KEY_APP = "streamer_kit_web_app_v1";
const STORAGE_KEY_BOT = "streamer_kit_web_bot_v1";
const STORAGE_KEY_LOYALTY = "streamer_kit_web_loyalty_v1";

const BROWSER_LIVE_MIC = "Browser Microphone (Live Input)";
const SYNTH_MIC_DEVICE = "Studio Voice Test Generator (Browser Sandbox)";
const BROWSER_MONITOR_OUT = "Headphones Monitor (Hear Processed Mic)";
const DEFAULT_OUTPUT_CABLE = "CABLE Input (VB-Audio Virtual Cable)";
const DEFAULT_STREAM_CABLE = "Stream Audio (Streamer Kit)";

const KNOWN_BOTS = new Set([
  "nightbot",
  "streamelements",
  "moobot",
  "fossabot",
  "wizebot",
  "botrix",
  "botrixoficial",
  "streamlabs",
  "cloudbot",
  "phantombot",
  "sery_bot",
]);

function makeDefaultFilters(gains: [number, number, number]): EqFilterBand[] {
  return [
    { index: 0, enabled: true, filter_type: "peaking", frequency: 120, gain: gains[0], q: 1.0 },
    { index: 1, enabled: true, filter_type: "peaking", frequency: 1200, gain: gains[1], q: 1.2 },
    { index: 2, enabled: true, filter_type: "peaking", frequency: 5200, gain: gains[2], q: 0.9 },
  ];
}

const BUILTIN_PRESETS: SonarMicPreset[] = [
  {
    id: "broadcast_low_pitch",
    name: "Broadcast — Deep Warm",
    parametric_eq_enabled: true,
    filters: makeDefaultFilters([3.2, -1.5, 2.4]),
    noise_gate: { enabled: true, threshold_db: -42, auto_enabled: true, auto_offset_db: 7, speech_only: true },
    compressor: { enabled: true, amount: 0.42 },
    noise_reduction: { enabled: true, background: 0.55, impact_enabled: true, impact: 0.45 },
    ai_noise_canceling: { enabled: true, mix: 0.85, engine: "deepfilter", post_filter: true },
    aec_enabled: false,
  },
  {
    id: "broadcast_high_pitch",
    name: "Broadcast — Crisp Clarity",
    parametric_eq_enabled: true,
    filters: makeDefaultFilters([1.2, 0.8, 3.6]),
    noise_gate: { enabled: true, threshold_db: -44, auto_enabled: true, auto_offset_db: 6, speech_only: true },
    compressor: { enabled: true, amount: 0.36 },
    noise_reduction: { enabled: true, background: 0.5, impact_enabled: true, impact: 0.35 },
    ai_noise_canceling: { enabled: true, mix: 0.8, engine: "deepfilter", post_filter: true },
    aec_enabled: false,
  },
  {
    id: "balanced",
    name: "Balanced — Natural Studio",
    parametric_eq_enabled: true,
    filters: makeDefaultFilters([1.0, 0.0, 1.5]),
    noise_gate: { enabled: true, threshold_db: -45, auto_enabled: true, auto_offset_db: 6, speech_only: true },
    compressor: { enabled: true, amount: 0.3 },
    noise_reduction: { enabled: true, background: 0.45, impact_enabled: false, impact: 0.25 },
    ai_noise_canceling: { enabled: true, mix: 0.72, engine: "deepfilter", post_filter: true },
    aec_enabled: false,
  },
  {
    id: "fps_clear_comms",
    name: "FPS Comms — Zero Keyboard",
    parametric_eq_enabled: true,
    filters: makeDefaultFilters([-1.5, 2.2, 3.0]),
    noise_gate: { enabled: true, threshold_db: -38, auto_enabled: true, auto_offset_db: 8, speech_only: true },
    compressor: { enabled: true, amount: 0.52 },
    noise_reduction: { enabled: true, background: 0.78, impact_enabled: true, impact: 0.75 },
    ai_noise_canceling: { enabled: true, mix: 0.94, engine: "deepfilter", post_filter: true },
    aec_enabled: false,
  },
];

function defaultMicSettings(): MicDspSettings {
  const first = BUILTIN_PRESETS[0];
  return {
    bypass: false,
    input_gain_db: 0,
    active_preset_id: first.id,
    parametric_eq_enabled: first.parametric_eq_enabled,
    filters: first.filters.map((f) => ({ ...f })),
    noise_gate: { ...first.noise_gate },
    compressor: { ...first.compressor },
    noise_reduction: { ...first.noise_reduction },
    ai_noise_canceling: { ...first.ai_noise_canceling },
    aec_enabled: first.aec_enabled,
    broadcast: {
      low_cut_enabled: true,
      low_cut_hz: 80,
      sm7b_warmth_enabled: true,
      warmth_amount: 0.35,
      deesser_enabled: true,
      deesser_amount: 0.4,
      agc_enabled: true,
      target_lufs: -16,
    },
  };
}

function defaultMicProfile(): PersistedMicProfile {
  return {
    selected_input: BROWSER_LIVE_MIC,
    selected_output: DEFAULT_OUTPUT_CABLE,
    auto_start_mic: false,
    favorites: ["broadcast_low_pitch", "fps_clear_comms"],
    custom_presets: [],
    settings: defaultMicSettings(),
  };
}

function defaultStrips(): StripConfig[] {
  return [
    {
      id: "game",
      label: "Game",
      monitor_volume: 0.85,
      monitor_muted: false,
      stream_volume: 0.75,
      stream_muted: false,
      vod_enabled: true,
      auto_duck: false,
    },
    {
      id: "voice",
      label: "Voice Chat",
      monitor_volume: 0.9,
      monitor_muted: false,
      stream_volume: 0.8,
      stream_muted: false,
      vod_enabled: true,
      auto_duck: false,
    },
    {
      id: "music",
      label: "Music",
      monitor_volume: 0.55,
      monitor_muted: false,
      stream_volume: 0.35,
      stream_muted: false,
      vod_enabled: false,
      auto_duck: true,
    },
    {
      id: "browser",
      label: "Apps & Browser",
      monitor_volume: 0.8,
      monitor_muted: false,
      stream_volume: 0.7,
      stream_muted: false,
      vod_enabled: true,
      auto_duck: false,
    },
  ];
}

function defaultAvailableApps(): AvailableAppInfo[] {
  return [
    { pid: 4120, app_key: "valorant-win64-shipping.exe", display_name: "VALORANT", process_name: "VALORANT-Win64-Shipping.exe", assigned_strip: "game", has_audio_session: true },
    { pid: 5280, app_key: "discord.exe", display_name: "Discord", process_name: "Discord.exe", assigned_strip: "voice", has_audio_session: true },
    { pid: 6390, app_key: "spotify.exe", display_name: "Spotify", process_name: "Spotify.exe", assigned_strip: "music", has_audio_session: true },
    { pid: 7410, app_key: "chrome.exe", display_name: "Google Chrome", process_name: "chrome.exe", assigned_strip: "browser", has_audio_session: true },
    { pid: 8820, app_key: "cs2.exe", display_name: "Counter-Strike 2", process_name: "cs2.exe", assigned_strip: null, has_audio_session: false },
  ];
}

function defaultChatConfig(): ChatConfig {
  return {
    twitch_channel: "",
    yt_horizontal_url: "",
    yt_vertical_url: "",
    kick_channel: "",
    kick_chatroom_id: "",
    streamer_name: "Streamer",
    hide_from_capture: true,
    auto_fade_secs: 10,
    mouse_dodge_enabled: true,
    hud_theme: "minimal",
    opacity: 0.85,
    font_size: 13,
    max_messages: 6,
    hotkeys_enabled: true,
    sound_enabled: true,
    sound_mode: "wakeup",
    sound_style: "soft_pop",
    sound_volume: 0.45,
    sound_cooldown_ms: 2500,
    tts_enabled: false,
    tts_mode: "all",
    tts_volume: 0.55,
    tts_rate: 1.15,
    tts_read_author: true,
    tts_max_chars: 120,
    filter_hide_bots: true,
    filter_hide_commands: false,
    filter_block_links: false,
    filter_block_caps: false,
    filter_blocked_words: "",
    filter_blocked_users: "",
  };
}

function defaultAppSettings(): AppGlobalSettings {
  return {
    close_to_tray: true,
    minimize_to_tray: true,
    always_hide_from_taskbar: false,
    start_minimized_to_tray: false,
    launch_at_startup: false,
    lock_hw_mic_volume: true,
    hw_mic_target_pct: 80,
    ultra_low_latency: true,
    auto_recover_audio: false,
    streamer_mode_discord_sync: true,
    streamer_mode_discord_hotkey: "Ctrl+Shift+Alt+F9",
    streamer_mode_auto_detect_obs_meld: false,
    streamer_mode_ensure_mic: true,
  };
}

function defaultMediaConfig(): MediaConfig {
  return {
    filter_mode: "all",
    theme: "glass",
    hide_when_paused: false,
    show_progress: true,
    show_platform_badge: true,
  };
}

const DEMO_TRACKS: NowPlayingInfo[] = [
  {
    title: "Midnight City (Synthwave Mix)",
    artist: "M83",
    album: "Hurry Up, We're Dreaming",
    source_app: "Spotify.exe",
    platform: "spotify",
    is_playing: true,
    position_secs: 42,
    duration_secs: 243,
  },
  {
    title: "Lofi Beats to Clutch Rank To",
    artist: "ChilledCow Radio",
    album: "YouTube Music Live",
    source_app: "chrome.exe",
    platform: "ytmusic",
    is_playing: true,
    position_secs: 95,
    duration_secs: 198,
  },
  {
    title: "Nightcall",
    artist: "Kavinsky",
    album: "OutRun",
    source_app: "Spotify.exe",
    platform: "spotify",
    is_playing: false,
    position_secs: 128,
    duration_secs: 258,
  },
];

function loadStorage<T>(key: string, fallback: T): T {
  try {
    if (typeof localStorage === "undefined") return fallback;
    const raw = localStorage.getItem(key);
    if (!raw) return fallback;
    const parsed = JSON.parse(raw) as Partial<T>;
    return { ...fallback, ...parsed };
  } catch {
    return fallback;
  }
}

function saveStorage<T>(key: string, value: T): void {
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(key, JSON.stringify(value));
    }
  } catch {
    // Ignore storage quota errors in sandboxed frames
  }
}

export function extractTwitchChannelSlug(input: string): string {
  const s = input.trim().replace(/\/+$/, "");
  if (!s) return "";
  const idx = s.toLowerCase().indexOf("twitch.tv/");
  const candidate = idx >= 0 ? s.slice(idx + 10).split(/[/?#]/)[0] : s;
  return candidate.replace(/^#/, "").replace(/[^a-zA-Z0-9_]/g, "").toLowerCase();
}

export function parseTwitchIrcLine(line: string): ChatMessage | null {
  if (!line.includes(" PRIVMSG #")) return null;
  const tags: Record<string, string> = {};
  let rest = line;
  if (line.startsWith("@")) {
    const sp = line.indexOf(" ");
    if (sp < 0) return null;
    const tagStr = line.slice(1, sp);
    rest = line.slice(sp + 1);
    for (const pair of tagStr.split(";")) {
      const eq = pair.indexOf("=");
      if (eq > 0) {
        tags[pair.slice(0, eq)] = pair.slice(eq + 1);
      }
    }
  }
  const privIdx = rest.indexOf(" PRIVMSG #");
  if (privIdx < 0) return null;
  const prefix = rest.slice(0, privIdx).trim();
  const msgPart = rest.slice(privIdx + 10);
  const colonIdx = msgPart.indexOf(" :");
  if (colonIdx < 0) return null;
  const text = msgPart.slice(colonIdx + 2).trim();
  if (!text) return null;

  let ircLogin = "";
  if (prefix.startsWith(":")) {
    const bang = prefix.indexOf("!");
    ircLogin = (bang > 1 ? prefix.slice(1, bang) : prefix.slice(1)).trim();
  }
  const author = tags["display-name"] || ircLogin || "TwitchUser";
  const color = tags["color"] || "#9146FF";
  const id = tags["id"] || `tw-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
  const badges: string[] = [];
  if (tags["badges"]) {
    for (const b of tags["badges"].split(",")) {
      const slash = b.indexOf("/");
      if (slash > 0) badges.push(b.slice(0, slash));
    }
  }
  return {
    id,
    platform: "twitch",
    author,
    color,
    text,
    badges,
    timestamp: new Date().toISOString(),
  };
}

export function isChatMessageBlocked(msg: ChatMessage, cfg: ChatConfig): boolean {
  const authorLow = msg.author.trim().toLowerCase();
  if (cfg.filter_hide_bots && KNOWN_BOTS.has(authorLow)) return true;
  if (cfg.filter_hide_commands && msg.text.trim().startsWith("!")) return true;
  if (cfg.filter_block_links && /https?:\/\/|www\.|\.[a-z]{2,}\//i.test(msg.text)) return true;
  if (cfg.filter_block_caps) {
    const letters = msg.text.replace(/[^a-zA-Z]/g, "");
    if (letters.length >= 8) {
      const upper = letters.replace(/[^A-Z]/g, "").length;
      if (upper / letters.length >= 0.8) return true;
    }
  }
  if (cfg.filter_blocked_users) {
    const users = cfg.filter_blocked_users
      .split(/[,\n]/)
      .map((u) => u.trim().replace(/^@+/, "").toLowerCase())
      .filter(Boolean);
    if (users.includes(authorLow)) return true;
  }
  if (cfg.filter_blocked_words) {
    const textLow = msg.text.toLowerCase();
    const words = cfg.filter_blocked_words
      .split(/[,\n]/)
      .map((w) => w.trim().toLowerCase())
      .filter(Boolean);
    if (words.some((w) => textLow.includes(w))) return true;
  }
  return false;
}

type ListenerEntry = {
  id: number;
  handler: EventCallback<unknown>;
};

interface RouterStoredConfig {
  strips: StripConfig[];
  app_assignments: Record<string, string>;
  monitor_master_volume: number;
  stream_master_volume: number;
  monitor_master_muted: boolean;
  stream_privacy_shield: boolean;
  auto_duck_enabled: boolean;
  obs_ws_port: number;
  stream_output_device: string;
  custom_cable_label: string;
}

export const WORKLET_PROCESSOR_CODE = `
class StreamerKitSpeechGateProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.sr = sampleRate || 48000;
    this.cfg = {
      bypass: false,
      muted: false,
      gateEnabled: true,
      autoEnabled: true,
      thresholdDb: -42,
      autoOffsetDb: 7,
      speechOnly: true,
      impactEnabled: true,
      impactAmount: 0.65,
      aiEnabled: true,
      aiMix: 0.85,
    };

    // 10ms lookahead circular buffer so word starts/consonants are never clipped
    this.lookaheadLen = Math.max(64, Math.round(this.sr * 0.010));
    this.lookaheadBuf = new Float32Array(this.lookaheadLen);
    this.lookaheadIdx = 0;

    // Sidechain 1st-order state variables: vocal body (130..820Hz) vs keystroke clack (>2.4kHz)
    this.hp130 = 0;
    this.lp820 = 0;
    this.lp2400 = 0;
    // Dedicated phase-aligned 2.4kHz splitter on the 10ms delayed output path
    this.outLp2400 = 0;
    this.a130 = 1 - Math.exp((-2 * Math.PI * 130) / this.sr);
    this.a820 = 1 - Math.exp((-2 * Math.PI * 820) / this.sr);
    this.a2400 = 1 - Math.exp((-2 * Math.PI * 2400) / this.sr);

    // Envelopes
    this.vocalEnv = 0;
    this.fullEnv = 0;
    this.clackEnv = 0;
    this.noiseFloor = 0.0016;
    this.gateGain = 0.0015;
    this.clackAtten = 1.0;

    // Gate state machine: 380ms conversational hold + 10ms speech confirmation (matches 10ms lookahead)
    this.hysteresisOpen = false;
    this.holdSamples = 0;
    this.speechConfirmSamples = 0;
    this.holdLimit = Math.round(this.sr * 0.38);
    this.confirmTarget = Math.round(this.sr * 0.010);

    // Precomputed smoothing coefficients
    this.attVocal = 1 - Math.exp(-1 / (0.008 * this.sr));
    this.relVocal = 1 - Math.exp(-1 / (0.075 * this.sr));
    this.attFull = 1 - Math.exp(-1 / (0.004 * this.sr));
    this.relFull = 1 - Math.exp(-1 / (0.065 * this.sr));
    this.attClack = 1 - Math.exp(-1 / (0.0012 * this.sr));
    this.relClack = 1 - Math.exp(-1 / (0.018 * this.sr));
    this.gateAtt = 1 - Math.exp(-1 / (0.0022 * this.sr));
    this.gateRel = 1 - Math.exp(-1 / (0.095 * this.sr));
    this.clackAtt = 1 - Math.exp(-1 / (0.0012 * this.sr));
    this.clackRel = 1 - Math.exp(-1 / (0.025 * this.sr));

    // Telemetry accumulator (~35ms cadence)
    this.meterSamples = 0;
    this.meterInSq = 0;
    this.meterOutSq = 0;
    this.meterPeriod = Math.round(this.sr * 0.035);

    this.port.onmessage = (ev) => {
      if (ev.data && typeof ev.data === "object") {
        Object.assign(this.cfg, ev.data);
      }
    };
  }

  process(inputs, outputs) {
    const input = inputs[0];
    const output = outputs[0];
    if (!input || !input[0] || !output || !output[0]) return true;

    const inCh = input[0];
    const outCh = output[0];
    const n = inCh.length;
    const c = this.cfg;

    for (let i = 0; i < n; i++) {
      const raw = inCh[i];
      this.meterInSq += raw * raw;

      // Split sidechain vocal body (130-820Hz) vs high-frequency mechanical clack (>2.4kHz)
      this.hp130 += this.a130 * (raw - this.hp130);
      const above130 = raw - this.hp130;
      this.lp820 += this.a820 * (above130 - this.lp820);
      const vocalBand = this.lp820;

      this.lp2400 += this.a2400 * (raw - this.lp2400);
      const highClack = raw - this.lp2400;

      const absVocal = Math.abs(vocalBand);
      const absFull = Math.abs(raw);
      const absClack = Math.abs(highClack);

      this.vocalEnv += (absVocal > this.vocalEnv ? this.attVocal : this.relVocal) * (absVocal - this.vocalEnv);
      this.fullEnv += (absFull > this.fullEnv ? this.attFull : this.relFull) * (absFull - this.fullEnv);
      this.clackEnv += (absClack > this.clackEnv ? this.attClack : this.relClack) * (absClack - this.clackEnv);

      // Adaptive room noise floor tracking when closed
      if (!this.hysteresisOpen && this.vocalEnv < 0.025) {
        this.noiseFloor += 0.00035 * (this.vocalEnv - this.noiseFloor);
        if (this.noiseFloor < 0.0002) this.noiseFloor = 0.0002;
        if (this.noiseFloor > 0.015) this.noiseFloor = 0.015;
      }

      const floorDb = 20 * Math.log10(this.noiseFloor + 1e-6);
      const vocalDb = 20 * Math.log10(this.vocalEnv + 1e-6);
      const fullDb = 20 * Math.log10(this.fullEnv + 1e-6);

      // Mechanical keyboard clicks blast >2.4kHz with weak sustained 130-820Hz chest voice
      const clackRatio = this.clackEnv / (this.vocalEnv + 1e-5);
      const isKeystroke = clackRatio > 1.25 && this.vocalEnv < 0.045;

      const openThresh = c.autoEnabled
        ? Math.max(-54, Math.min(-36, floorDb + Math.max(7, c.autoOffsetDb || 7)))
        : (c.thresholdDb ?? -42);
      const closeThresh = openThresh - 6.0;

      if (!c.gateEnabled || c.bypass) {
        this.hysteresisOpen = true;
        this.holdSamples = this.holdLimit;
      } else {
        const speechVoicePresent = vocalDb >= openThresh && (!c.speechOnly || !isKeystroke);
        const continuingSpeech =
          this.hysteresisOpen &&
          ((vocalDb >= closeThresh - 3 && !isKeystroke) || (fullDb >= closeThresh && clackRatio < 2.2));

        if (this.hysteresisOpen) {
          if (continuingSpeech) {
            this.holdSamples = this.holdLimit;
          } else if (this.holdSamples > 0) {
            this.holdSamples -= 1;
          } else {
            this.hysteresisOpen = false;
            this.speechConfirmSamples = 0;
          }
        } else {
          if (speechVoicePresent) {
            this.speechConfirmSamples += 1;
            if (this.speechConfirmSamples >= this.confirmTarget) {
              this.hysteresisOpen = true;
              this.holdSamples = this.holdLimit;
              this.speechConfirmSamples = 0;
            }
          } else if (this.speechConfirmSamples > 0) {
            this.speechConfirmSamples -= 1;
          }
        }
      }

      // Push into 10ms lookahead buffer and pull delayed audio
      const delayed = this.lookaheadBuf[this.lookaheadIdx];
      this.lookaheadBuf[this.lookaheadIdx] = raw;
      this.lookaheadIdx = (this.lookaheadIdx + 1) % this.lookaheadLen;

      // Phase-aligned 2.4kHz split on the delayed audio path (zero time-jump clicks)
      this.outLp2400 += this.a2400 * (delayed - this.outLp2400);
      const delayedLow = this.outLp2400;
      const delayedHigh = delayed - delayedLow;

      // Smooth downward expander gain (no sudden hard chops, and NEVER lifts on keystrokes while closed)
      let targetGain = 1.0;
      if (c.muted) {
        targetGain = 0.0;
      } else if (!c.bypass && c.gateEnabled && !this.hysteresisOpen) {
        if (isKeystroke) {
          targetGain = 0.0015; // -56 dB hard rejection for mechanical keystrokes while silent
        } else {
          const underDb = Math.max(10.0, closeThresh - vocalDb);
          const attenDb = Math.min(56.0, Math.max(36.0, underDb * 3.0));
          targetGain = Math.pow(10, -attenDb / 20);
        }
      }

      const gCoeff = targetGain > this.gateGain ? this.gateAtt : this.gateRel;
      this.gateGain += gCoeff * (targetGain - this.gateGain);

      // Inline keyboard impact de-clicker (tames >2.4kHz keystrokes even while talking)
      let y = delayed;
      if (!c.bypass && (c.impactEnabled || c.aiEnabled)) {
        const strength = Math.max(c.impactEnabled ? (c.impactAmount || 0.5) : 0, c.aiEnabled ? (c.aiMix || 0.7) * 0.85 : 0);
        const targetClack =
          clackRatio > 1.65 && this.clackEnv > 0.007
            ? Math.max(0.10, 1.0 - strength * 0.90)
            : 1.0;
        const cc = targetClack < this.clackAtten ? this.clackAtt : this.clackRel;
        this.clackAtten += cc * (targetClack - this.clackAtten);
        if (this.clackAtten < 0.995) {
          y = delayedLow + delayedHigh * this.clackAtten;
        }
      }

      const outSample = y * this.gateGain;
      outCh[i] = outSample;
      for (let ch = 1; ch < output.length; ch++) {
        output[ch][i] = outSample;
      }
      this.meterOutSq += outSample * outSample;
      this.meterSamples += 1;
    }

    if (this.meterSamples >= this.meterPeriod) {
      const rmsIn = Math.sqrt(this.meterInSq / this.meterSamples);
      const rmsOut = Math.sqrt(this.meterOutSq / this.meterSamples);
      const inputDb = Math.max(-90, 20 * Math.log10(rmsIn + 1e-5));
      const outputDb = c.muted ? -90 : Math.max(-90, 20 * Math.log10(rmsOut + 1e-5));
      const noiseFloorDb = Math.max(-80, Math.min(-35, 20 * Math.log10(this.noiseFloor + 1e-6)));
      const vadProb = this.hysteresisOpen && !c.muted ? Math.min(1, Math.max(0.15, (inputDb + 54) / 30)) : 0.04;
      this.port.postMessage({
        inputDb,
        outputDb,
        noiseFloorDb,
        gateOpen: this.hysteresisOpen && !c.muted,
        vadProb,
      });
      this.meterSamples = 0;
      this.meterInSq = 0;
      this.meterOutSq = 0;
    }

    return true;
  }
}
registerProcessor("streamer-kit-speech-gate", StreamerKitSpeechGateProcessor);
`;

class WebSandboxRuntime {
  private listeners = new Map<string, ListenerEntry[]>();
  private nextListenerId = 1;

  // Persistent state
  private micProfile: PersistedMicProfile;
  private appSettings: AppGlobalSettings;
  private routerConfig: RouterStoredConfig;
  private availableApps: AvailableAppInfo[];
  private chatConfig: ChatConfig;
  private mediaConfig: MediaConfig;

  // Live runtime state
  private micRunning = false;
  private micMuted = false;
  private micRouteStatus = "Stopped — click Start AI Mic (Web Audio Live Engine)";
  private micContext: AudioContext | null = null;
  private micStream: MediaStream | null = null;
  private micInputAnalyser: AnalyserNode | null = null;
  private micOutputAnalyser: AnalyserNode | null = null;
  private micGainNode: GainNode | null = null;
  private micHighpassNode: BiquadFilterNode | null = null;
  private micEqNodes: BiquadFilterNode[] = [];
  private micCompNode: DynamicsCompressorNode | null = null;
  private micGateGainNode: GainNode | null = null;
  private micWorkletNode: AudioWorkletNode | null = null;
  private micWorkletMetrics: {
    inputDb: number;
    outputDb: number;
    noiseFloorDb: number;
    gateOpen: boolean;
    vadProb: number;
  } | null = null;
  private fallbackGateOpen = false;
  private fallbackGateHoldUntil = 0;
  private micProcessedDest: MediaStreamAudioDestinationNode | null = null;
  private micTimeBuf = new Float32Array(512);
  private micOutBuf = new Float32Array(512);
  private micRecorder: MediaRecorder | null = null;
  private micRecordedChunks: BlobPart[] = [];
  private micRecordedUrl: string | null = null;
  private micPlaybackAudio: HTMLAudioElement | null = null;
  private micRecordingTest = false;
  private micPlayingTest = false;
  private micHasTestClip = false;
  private micTestClipSecs = 0;
  private micRecordStartedAt = 0;
  private micSynthPhase = 0;
  private micLastVoiceActive = false;
  private micUnderrunCount = 0;
  private micBacklogTrimCount = 0;
  private micRecoveryCount = 0;
  private micLastRecoveryReason = "";

  private previewStreamInHeadphones = false;
  private streamCableActive = true;
  private knownOutputCables: string[] = [
    DEFAULT_STREAM_CABLE,
    DEFAULT_OUTPUT_CABLE,
    "Speakers / Headphones (Browser Audio)",
  ];

  private chatStatus: ChatStatus = {
    twitch_connected: false,
    yt_h_connected: false,
    yt_v_connected: false,
    kick_connected: false,
    blocked_count: 0,
    last_error: null,
  };
  private chatOverlay: ChatOverlayState;
  private recentMessages: ChatMessage[] = [];
  private twitchWs: WebSocket | null = null;
  private kickWs: WebSocket | null = null;
  private peekTimer: number | null = null;
  private hotkeysBound = false;
  private streamerModeActive = false;

  private trackIdx = 0;
  private nowPlaying: NowPlayingInfo = { ...DEMO_TRACKS[0] };
  private botEngine: SandboxBotEngine;
  private twitchStatus: TwitchAuthStatus = {
    connected: false,
    client_id: "",
    user_id: "",
    login: "",
    display_name: "",
    eventsub_connected: false,
    last_error: null,
  };
  private demoChannelInfo: TwitchChannelInfo = {
    broadcaster_id: "demo-1001",
    broadcaster_login: "streamerkit_demo",
    broadcaster_name: "StreamerKitDemo",
    title: "Ranked Grind + Testing Streamer Kit Bot!",
    game_id: "516575",
    game_name: "VALORANT",
    tags: ["English", "StreamerKit"],
  };
  private demoTwitchRewards: TwitchCustomReward[] = [
    {
      id: "tw-demo-skip",
      title: "Skip Current Song",
      cost: 500,
      prompt: "Skip the currently playing Spotify / YT Music song!",
      is_enabled: true,
      is_paused: false,
      is_user_input_required: false,
      global_cooldown_seconds: 60,
      max_per_stream: 0,
      max_per_user_per_stream: 0,
      background_color: "#5C0A34",
    },
    {
      id: "tw-demo-hero",
      title: "Pick My Hero",
      cost: 5000,
      prompt: "Tell me which hero / agent to play next match!",
      is_enabled: true,
      is_paused: false,
      is_user_input_required: true,
      global_cooldown_seconds: 300,
      max_per_stream: 3,
      max_per_user_per_stream: 1,
      background_color: "#EC4899",
    },
    {
      id: "tw-demo-first",
      title: "1st !",
      cost: 300,
      prompt: "Claim 1st in chat today!",
      is_enabled: true,
      is_paused: false,
      is_user_input_required: false,
      global_cooldown_seconds: 0,
      max_per_stream: 1,
      max_per_user_per_stream: 1,
      background_color: "#772CE8",
    },
  ];
  private youtubeStatus: YouTubeAuthStatus = { ...DEFAULT_YOUTUBE_STATUS };
  private demoYouTubeBroadcasts: YouTubeBroadcastInfo[] = [
    {
      id: "yt-bcast-h1",
      title: "Live Ranked Grind (Horizontal 16:9)",
      description: "Live on YouTube Horizontal — !commands in chat!",
      live_chat_id: "demo-chat-h1",
      life_cycle_status: "live",
    },
    {
      id: "yt-bcast-v1",
      title: "Live Ranked Grind — Shorts Vertical Feed",
      description: "Live on YouTube Shorts!",
      live_chat_id: "demo-chat-v1",
      life_cycle_status: "live",
    },
  ];

  constructor() {
    this.micProfile = loadStorage(STORAGE_KEY_MIC, defaultMicProfile());
    this.appSettings = loadStorage(STORAGE_KEY_APP, defaultAppSettings());
    const defaultRouter: RouterStoredConfig = {
      strips: defaultStrips(),
      app_assignments: {
        "valorant-win64-shipping.exe": "game",
        "discord.exe": "voice",
        "spotify.exe": "music",
        "chrome.exe": "browser",
      },
      monitor_master_volume: 1.0,
      stream_master_volume: 1.0,
      monitor_master_muted: false,
      stream_privacy_shield: false,
      auto_duck_enabled: true,
      obs_ws_port: 4455,
      stream_output_device: DEFAULT_STREAM_CABLE,
      custom_cable_label: "Stream Audio",
    };
    this.routerConfig = loadStorage(STORAGE_KEY_ROUTER, defaultRouter);
    this.availableApps = defaultAvailableApps().map((app) => ({
      ...app,
      assigned_strip: this.routerConfig.app_assignments[app.app_key] ?? null,
    }));
    this.chatConfig = loadStorage(STORAGE_KEY_CHAT, defaultChatConfig());
    this.mediaConfig = loadStorage(STORAGE_KEY_MEDIA, defaultMediaConfig());
    const loadedBotCfg = loadStorage(STORAGE_KEY_BOT, createDefaultBotConfig());
    const loadedLoyalty = loadStorage<Record<string, ViewerBalance>>(STORAGE_KEY_LOYALTY, {
      alexfps: {
        username: "alexfps",
        display_name: "AlexFPS",
        platform: "twitch",
        points: 620,
        messages: 42,
        last_seen_iso: new Date().toISOString(),
      },
      mayastreams: {
        username: "mayastreams",
        display_name: "MayaStreams",
        platform: "yt-h",
        points: 340,
        messages: 25,
        last_seen_iso: new Date().toISOString(),
      },
    });
    this.botEngine = new SandboxBotEngine(loadedBotCfg, loadedLoyalty);
    this.chatOverlay = {
      visible: false,
      clickthrough: true,
      hide_from_capture: this.chatConfig.hide_from_capture,
      cursor_hovering: false,
      peeking: false,
    };

    this.bindGlobalHotkeys();
    this.startNowPlayingTicker();
  }

  private executeSandboxBotAction(res: BotProcessResult): void {
    const action = res.action;
    if (!action) return;
    if (action.action_type === "mute_mic") {
      const secs = Math.max(1, Math.min(300, action.duration_secs || 10));
      const wasMuted = this.micMuted;
      this.micMuted = true;
      this.emit("mic-mute-changed", true);
      if (!wasMuted && typeof window !== "undefined") {
        window.setTimeout(() => {
          this.micMuted = false;
          this.emit("mic-mute-changed", false);
        }, secs * 1000);
      }
    } else if (action.action_type === "tts_alert") {
      this.emit("bot-tts-event", {
        user: action.user,
        text: action.tts_text || `${action.user} redeemed ${action.reward_title}`,
        reward_title: action.reward_title,
        timestamp: new Date().toISOString(),
      });
    } else if (action.action_type === "skip_song") {
      this.trackIdx = (this.trackIdx + 1) % DEMO_TRACKS.length;
      this.nowPlaying = { ...DEMO_TRACKS[this.trackIdx], is_playing: true, position_secs: 0 };
      this.emit("media-update", this.getFilteredNowPlaying());
    } else if (action.action_type === "sound_alert") {
      this.emit("bot-sound-event", {
        sound: (action.target || "chime").toLowerCase(),
        user: action.user,
        reward_title: action.reward_title,
        timestamp: new Date().toISOString(),
      });
    }
  }

  private bindGlobalHotkeys(): void {
    if (this.hotkeysBound || typeof window === "undefined") return;
    this.hotkeysBound = true;
    window.addEventListener("keydown", (e) => {
      if (!e.altKey || e.ctrlKey || e.metaKey) return;
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT")) {
        return;
      }
      const key = e.key.toLowerCase();
      if (key === "m") {
        e.preventDefault();
        void this.invoke("toggle_mic_mute");
      } else if (key === "s") {
        e.preventDefault();
        void this.invoke("toggle_streamer_mode");
      } else if (this.chatConfig.hotkeys_enabled && key === "g") {
        e.preventDefault();
        void this.invoke("set_chat_overlay_visible", { visible: !this.chatOverlay.visible });
      } else if (this.chatConfig.hotkeys_enabled && key === "l") {
        e.preventDefault();
        void this.invoke("set_chat_overlay_clickthrough", { clickthrough: !this.chatOverlay.clickthrough });
      } else if (this.chatConfig.hotkeys_enabled && key === "c") {
        e.preventDefault();
        void this.invoke("trigger_chat_peek");
      }
    });
  }

  private startNowPlayingTicker(): void {
    if (typeof window === "undefined") return;
    window.setInterval(() => {
      if (!this.nowPlaying.is_playing || this.nowPlaying.duration_secs <= 0) return;
      const nextPos = this.nowPlaying.position_secs + 1;
      if (nextPos >= this.nowPlaying.duration_secs) {
        this.trackIdx = (this.trackIdx + 1) % DEMO_TRACKS.length;
        this.nowPlaying = { ...DEMO_TRACKS[this.trackIdx], is_playing: true, position_secs: 0 };
      } else {
        this.nowPlaying = { ...this.nowPlaying, position_secs: nextPos };
      }
      this.emit("media-update", this.getFilteredNowPlaying());
    }, 1000);
  }

  private emit<T>(eventName: string, payload: T): void {
    const list = this.listeners.get(eventName);
    if (!list || list.length === 0) return;
    const ev: Event<T> = {
      event: eventName,
      id: Date.now(),
      payload,
    };
    for (const item of [...list]) {
      try {
        item.handler(ev as Event<unknown>);
      } catch {
        // Isolate subscriber errors
      }
    }
  }

  public listen<T>(eventName: string, handler: EventCallback<T>): Promise<UnlistenFn> {
    const id = this.nextListenerId++;
    const list = this.listeners.get(eventName) ?? [];
    list.push({ id, handler: handler as EventCallback<unknown> });
    this.listeners.set(eventName, list);
    return Promise.resolve(() => {
      const current = this.listeners.get(eventName);
      if (!current) return;
      this.listeners.set(
        eventName,
        current.filter((item) => item.id !== id)
      );
    });
  }

  private getFilteredNowPlaying(): NowPlayingInfo {
    const mode = this.mediaConfig.filter_mode;
    const t = this.nowPlaying;
    const matches =
      mode === "all" ||
      (mode === "music_only" && (t.platform === "spotify" || t.platform === "ytmusic")) ||
      (mode === "spotify" && t.platform === "spotify") ||
      (mode === "ytmusic" && t.platform === "ytmusic");
    if (!matches) {
      return {
        title: "Nothing Playing",
        artist: `Filtered by ${mode}`,
        album: "",
        source_app: "",
        platform: "other",
        is_playing: false,
        position_secs: 0,
        duration_secs: 0,
      };
    }
    return { ...t };
  }

  private allPresets(): SonarMicPreset[] {
    return [...BUILTIN_PRESETS, ...this.micProfile.custom_presets];
  }

  private applyWebAudioDspSettings(): void {
    const s = this.micProfile.settings;
    if (this.micGainNode && this.micContext) {
      const gainLinear = this.micMuted ? 0 : Math.pow(10, (s.input_gain_db || 0) / 20);
      this.micGainNode.gain.setTargetAtTime(gainLinear, this.micContext.currentTime, 0.02);
    }
    if (this.micHighpassNode && this.micContext) {
      const freq = !s.bypass && s.broadcast.low_cut_enabled ? s.broadcast.low_cut_hz : 20;
      this.micHighpassNode.frequency.setTargetAtTime(freq, this.micContext.currentTime, 0.02);
    }
    this.micEqNodes.forEach((node, idx) => {
      const band = s.filters[idx];
      if (!band || !this.micContext) return;
      node.frequency.setTargetAtTime(Math.max(40, Math.min(18000, band.frequency)), this.micContext.currentTime, 0.02);
      node.Q.setTargetAtTime(Math.max(0.2, Math.min(10, band.q || 1)), this.micContext.currentTime, 0.02);
      const gain = !s.bypass && s.parametric_eq_enabled && band.enabled ? band.gain : 0;
      node.gain.setTargetAtTime(gain, this.micContext.currentTime, 0.02);
    });
    if (this.micCompNode && this.micContext) {
      const active = !s.bypass && s.compressor.enabled;
      const amt = s.compressor.amount || 0;
      this.micCompNode.threshold.setTargetAtTime(active ? -16 - amt * 16 : 0, this.micContext.currentTime, 0.02);
      this.micCompNode.ratio.setTargetAtTime(active ? 1.5 + amt * 3.5 : 1, this.micContext.currentTime, 0.02);
    }
    if (this.micWorkletNode) {
      this.micWorkletNode.port.postMessage({
        bypass: s.bypass,
        muted: this.micMuted,
        gateEnabled: s.noise_gate.enabled,
        autoEnabled: s.noise_gate.auto_enabled,
        thresholdDb: s.noise_gate.threshold_db,
        autoOffsetDb: s.noise_gate.auto_offset_db,
        speechOnly: s.noise_gate.speech_only !== false,
        impactEnabled: s.noise_reduction.enabled && s.noise_reduction.impact_enabled,
        impactAmount: s.noise_reduction.impact,
        aiEnabled: s.ai_noise_canceling.enabled,
        aiMix: s.ai_noise_canceling.mix,
      });
    }
    if (this.micStream) {
      const audioTrack = this.micStream.getAudioTracks()[0];
      if (audioTrack && typeof audioTrack.applyConstraints === "function") {
        void audioTrack
          .applyConstraints({
            noiseSuppression: !s.bypass && s.ai_noise_canceling.enabled,
            echoCancellation: !s.bypass && s.aec_enabled,
            autoGainControl: false,
          })
          .catch(() => {
            // Some browser audio drivers reject dynamic constraint updates; AudioWorklet DSP still handles gating
          });
      }
    }
  }

  private async startWebMic(inputDevice?: string | null, outputDevice?: string | null): Promise<void> {
    await this.stopWebMic();
    const chosenIn = inputDevice || this.micProfile.selected_input || BROWSER_LIVE_MIC;
    const chosenOut = outputDevice || this.micProfile.selected_output || DEFAULT_OUTPUT_CABLE;
    this.micProfile.selected_input = chosenIn;
    this.micProfile.selected_output = chosenOut;
    saveStorage(STORAGE_KEY_MIC, this.micProfile);

    if (chosenIn !== SYNTH_MIC_DEVICE) {
      if (typeof navigator === "undefined" || !navigator.mediaDevices?.getUserMedia) {
        throw new Error(
          "Browser microphone API unavailable here. Select 'Studio Voice Test Generator (Browser Sandbox)' to test meters without a physical mic."
        );
      }
      const devices = await navigator.mediaDevices.enumerateDevices().catch(() => []);
      const match =
        chosenIn === BROWSER_LIVE_MIC
          ? undefined
          : devices.find((d) => d.kind === "audioinput" && d.label === chosenIn);

      let stream: MediaStream;
      try {
        stream = await navigator.mediaDevices.getUserMedia({
          audio: {
            deviceId: match?.deviceId ? { exact: match.deviceId } : undefined,
            echoCancellation: this.micProfile.settings.aec_enabled,
            noiseSuppression: this.micProfile.settings.ai_noise_canceling.enabled,
            autoGainControl: false,
          },
        });
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        throw new Error(
          `Microphone permission denied or unavailable (${msg}). Allow microphone access in your browser, or choose '${SYNTH_MIC_DEVICE}' in the Input dropdown.`,
          { cause: err }
        );
      }

      const ctx = new AudioContext();
      if (ctx.state === "suspended") {
        await ctx.resume().catch(() => {});
      }
      const source = ctx.createMediaStreamSource(stream);
      const inAnalyser = ctx.createAnalyser();
      inAnalyser.fftSize = 512;
      const gain = ctx.createGain();
      const hpf = ctx.createBiquadFilter();
      hpf.type = "highpass";
      const eqNodes = this.micProfile.settings.filters.map((band) => {
        const bq = ctx.createBiquadFilter();
        bq.type = "peaking";
        bq.frequency.value = band.frequency;
        bq.Q.value = band.q || 1.0;
        bq.gain.value = band.gain;
        return bq;
      });
      const comp = ctx.createDynamicsCompressor();
      comp.attack.value = 0.015;
      comp.release.value = 0.15;
      const gateGain = ctx.createGain();
      const outAnalyser = ctx.createAnalyser();
      outAnalyser.fftSize = 512;
      const processedDest = ctx.createMediaStreamDestination();

      let workletNode: AudioWorkletNode | null = null;
      if (typeof ctx.audioWorklet !== "undefined" && typeof AudioWorkletNode !== "undefined") {
        const blob = new Blob([WORKLET_PROCESSOR_CODE], { type: "application/javascript" });
        const modUrl = URL.createObjectURL(blob);
        try {
          await ctx.audioWorklet.addModule(modUrl);
          workletNode = new AudioWorkletNode(ctx, "streamer-kit-speech-gate");
          workletNode.port.onmessage = (ev) => {
            if (ev.data && typeof ev.data === "object") {
              this.micWorkletMetrics = ev.data as {
                inputDb: number;
                outputDb: number;
                noiseFloorDb: number;
                gateOpen: boolean;
                vadProb: number;
              };
            }
          };
        } catch {
          workletNode = null;
        } finally {
          URL.revokeObjectURL(modUrl);
        }
      }

      source.connect(inAnalyser);
      inAnalyser.connect(gain);
      gain.connect(hpf);
      let chain: AudioNode = hpf;
      if (workletNode) {
        chain.connect(workletNode);
        chain = workletNode;
      }
      for (const eq of eqNodes) {
        chain.connect(eq);
        chain = eq;
      }
      chain.connect(comp);
      comp.connect(gateGain);
      gateGain.connect(outAnalyser);
      outAnalyser.connect(processedDest);
      if (chosenOut === BROWSER_MONITOR_OUT) {
        outAnalyser.connect(ctx.destination);
      }

      this.micContext = ctx;
      this.micStream = stream;
      this.micInputAnalyser = inAnalyser;
      this.micOutputAnalyser = outAnalyser;
      this.micGainNode = gain;
      this.micHighpassNode = hpf;
      this.micEqNodes = eqNodes;
      this.micCompNode = comp;
      this.micGateGainNode = gateGain;
      this.micWorkletNode = workletNode;
      this.micWorkletMetrics = null;
      this.fallbackGateOpen = false;
      this.fallbackGateHoldUntil = 0;
      this.micProcessedDest = processedDest;
      this.applyWebAudioDspSettings();
      this.micRunning = true;
      const liveTrackName = stream.getAudioTracks()[0]?.label || chosenIn;
      const dspLabel = workletNode
        ? "Web AudioWorklet 10ms Lookahead + Keystroke Gate"
        : "Web Audio DSP";
      this.micRouteStatus = `${liveTrackName} (${dspLabel}) → ${chosenOut}`;
      return;
    }

    this.micRunning = true;
    this.micRouteStatus = `${chosenIn} (48 kHz Web DSP Sandbox) → ${chosenOut}`;
  }

  private async stopWebMic(): Promise<void> {
    this.stopTestRecordInternal();
    this.stopTestPlaybackInternal();
    this.micRunning = false;
    this.micLastVoiceActive = false;
    if (this.micWorkletNode) {
      try {
        this.micWorkletNode.port.onmessage = null;
        this.micWorkletNode.disconnect();
      } catch {
        // ignore
      }
      this.micWorkletNode = null;
    }
    this.micWorkletMetrics = null;
    if (this.micStream) {
      for (const track of this.micStream.getTracks()) {
        track.stop();
      }
      this.micStream = null;
    }
    if (this.micContext) {
      try {
        await this.micContext.close();
      } catch {
        // ignore close error
      }
      this.micContext = null;
    }
    this.micInputAnalyser = null;
    this.micOutputAnalyser = null;
    this.micGainNode = null;
    this.micHighpassNode = null;
    this.micEqNodes = [];
    this.micCompNode = null;
    this.micGateGainNode = null;
    this.micProcessedDest = null;
    this.micRouteStatus = "Stopped";
  }

  private startTestRecordInternal(): void {
    this.stopTestPlaybackInternal();
    this.micRecordingTest = true;
    this.micRecordStartedAt = Date.now();
    this.micRecordedChunks = [];

    const recordStream = this.micProcessedDest?.stream ?? this.micStream;
    if (recordStream && typeof MediaRecorder !== "undefined") {
      try {
        const rec = new MediaRecorder(recordStream);
        rec.ondataavailable = (ev) => {
          if (ev.data.size > 0) this.micRecordedChunks.push(ev.data);
        };
        rec.onstop = () => {
          if (this.micRecordedChunks.length > 0) {
            if (this.micRecordedUrl) URL.revokeObjectURL(this.micRecordedUrl);
            const blob = new Blob(this.micRecordedChunks, { type: rec.mimeType || "audio/webm" });
            this.micRecordedUrl = URL.createObjectURL(blob);
            this.micHasTestClip = true;
            this.micTestClipSecs = Math.max(0.5, (Date.now() - this.micRecordStartedAt) / 1000);
          }
        };
        rec.start();
        this.micRecorder = rec;
      } catch {
        this.micRecorder = null;
      }
    }
  }

  private stopTestRecordInternal(): void {
    if (!this.micRecordingTest) return;
    this.micRecordingTest = false;
    if (this.micRecorder && this.micRecorder.state !== "inactive") {
      try {
        this.micRecorder.stop();
      } catch {
        // ignore
      }
      this.micRecorder = null;
    } else {
      this.micHasTestClip = true;
      this.micTestClipSecs = Math.max(1.0, Math.min(10.0, (Date.now() - this.micRecordStartedAt) / 1000));
    }
  }

  private stopTestPlaybackInternal(): void {
    this.micPlayingTest = false;
    if (this.micPlaybackAudio) {
      this.micPlaybackAudio.pause();
      this.micPlaybackAudio.currentTime = 0;
      this.micPlaybackAudio = null;
    }
  }

  private toggleTestPlaybackInternal(): boolean {
    if (this.micPlayingTest) {
      this.stopTestPlaybackInternal();
      return false;
    }
    if (!this.micHasTestClip) {
      throw new Error("Record a voice test clip first.");
    }
    this.micPlayingTest = true;
    if (this.micRecordedUrl) {
      const audio = new Audio(this.micRecordedUrl);
      audio.onended = () => {
        this.micPlayingTest = false;
        this.micPlaybackAudio = null;
      };
      audio.play().catch(() => {
        this.micPlayingTest = false;
      });
      this.micPlaybackAudio = audio;
    } else {
      // Synthesize a pleasant vocal-formant test chime playback when using Studio Voice Test Generator
      try {
        const ctx = new AudioContext();
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = "triangle";
        osc.frequency.setValueAtTime(196, ctx.currentTime);
        osc.frequency.linearRampToValueAtTime(246.94, ctx.currentTime + 0.35);
        osc.frequency.linearRampToValueAtTime(220, ctx.currentTime + 0.75);
        gain.gain.setValueAtTime(0.08, ctx.currentTime);
        gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 1.1);
        osc.connect(gain);
        gain.connect(ctx.destination);
        osc.start();
        osc.stop(ctx.currentTime + 1.15);
        window.setTimeout(() => {
          this.micPlayingTest = false;
          ctx.close().catch(() => {});
        }, 1200);
      } catch {
        this.micPlayingTest = false;
      }
    }
    return true;
  }

  private computeMicMeters(): MicMeterSnapshot {
    const s = this.micProfile.settings;
    let inputDb = -90;
    let outputDb = -90;
    let noiseFloorDb = -54.5;
    let vadProb = 0;
    let gateOpen = false;
    let grDb = 0;

    if (this.micRunning) {
      if (this.micWorkletNode && this.micWorkletMetrics) {
        inputDb = this.micWorkletMetrics.inputDb;
        outputDb = this.micWorkletMetrics.outputDb;
        noiseFloorDb = this.micWorkletMetrics.noiseFloorDb;
        gateOpen = this.micWorkletMetrics.gateOpen;
        vadProb = this.micWorkletMetrics.vadProb;
        grDb = this.micCompNode ? Math.abs(this.micCompNode.reduction) : 0;
      } else if (this.micInputAnalyser && this.micOutputAnalyser && this.micContext) {
        this.micInputAnalyser.getFloatTimeDomainData(this.micTimeBuf);
        this.micOutputAnalyser.getFloatTimeDomainData(this.micOutBuf);
        let sumIn = 0;
        let sumOut = 0;
        for (let i = 0; i < this.micTimeBuf.length; i++) {
          sumIn += this.micTimeBuf[i] * this.micTimeBuf[i];
          sumOut += this.micOutBuf[i] * this.micOutBuf[i];
        }
        const rmsIn = Math.sqrt(sumIn / this.micTimeBuf.length);
        const rmsOut = Math.sqrt(sumOut / this.micOutBuf.length);
        inputDb = Math.max(-90, 20 * Math.log10(rmsIn + 1e-5));
        const openThresh = s.noise_gate.enabled ? s.noise_gate.threshold_db : -85;
        const closeThresh = openThresh - 6;
        const now = Date.now();
        if (s.bypass || !s.noise_gate.enabled) {
          this.fallbackGateOpen = true;
        } else if (inputDb >= openThresh) {
          this.fallbackGateOpen = true;
          this.fallbackGateHoldUntil = now + 320;
        } else if (this.fallbackGateOpen && inputDb >= closeThresh) {
          this.fallbackGateHoldUntil = now + 320;
        } else if (now > this.fallbackGateHoldUntil) {
          this.fallbackGateOpen = false;
        }
        gateOpen = this.fallbackGateOpen;
        if (this.micGateGainNode) {
          this.micGateGainNode.gain.setTargetAtTime(
            gateOpen && !this.micMuted ? 1.0 : 0.002,
            this.micContext.currentTime,
            gateOpen ? 0.004 : 0.08
          );
        }
        outputDb = this.micMuted ? -90 : Math.max(-90, 20 * Math.log10(rmsOut + 1e-5));
        vadProb = gateOpen && !this.micMuted ? Math.min(1, Math.max(0, (inputDb + 55) / 35)) : 0;
        grDb = this.micCompNode ? Math.abs(this.micCompNode.reduction) : 0;
      } else {
        // Realistic cadence simulation (periodic speaking bursts + quiet room floor)
        this.micSynthPhase += 0.14;
        const speechCycle = Math.sin(this.micSynthPhase * 0.65);
        const isSpeaking = speechCycle > -0.15;
        const floor = -54 + Math.sin(this.micSynthPhase * 3.1) * 1.4;
        const speech = -22 + Math.sin(this.micSynthPhase * 2.4) * 5.5 + Math.cos(this.micSynthPhase * 5.1) * 2.5;
        inputDb = (isSpeaking ? speech : floor) + (s.input_gain_db || 0);
        const thresh = s.noise_gate.enabled ? s.noise_gate.threshold_db : -85;
        gateOpen = s.bypass || !s.noise_gate.enabled || inputDb >= thresh;
        if (this.micMuted) {
          outputDb = -90;
        } else if (!gateOpen) {
          outputDb = -88;
        } else {
          const compReduction = !s.bypass && s.compressor.enabled ? Math.max(0, (inputDb + 28) * s.compressor.amount * 0.45) : 0;
          grDb = compReduction;
          const agcBoost = !s.bypass && s.broadcast.agc_enabled ? 3.5 : 0;
          outputDb = Math.min(-1.5, inputDb - compReduction + agcBoost);
        }
        vadProb = isSpeaking && !this.micMuted ? 0.91 : 0.06;
      }
    }

    this.micLastVoiceActive = this.micRunning && !this.micMuted && gateOpen && vadProb > 0.5;
    if (this.micRecordingTest && Date.now() - this.micRecordStartedAt >= 8000) {
      this.stopTestRecordInternal();
    }

    const lat = this.computeMicLatency();

    return {
      running: this.micRunning,
      muted: this.micMuted,
      input_db: Number(inputDb.toFixed(1)),
      output_db: Number(outputDb.toFixed(1)),
      noise_floor_db: Number(noiseFloorDb.toFixed(1)),
      gate_open: gateOpen,
      gain_reduction_db: Number(grDb.toFixed(1)),
      deesser_gr_db: this.micLastVoiceActive && s.broadcast.deesser_enabled && !s.bypass ? 1.8 : 0,
      agc_gain_db: this.micLastVoiceActive && s.broadcast.agc_enabled && !s.bypass ? 2.4 : 0,
      lufs_short: this.micLastVoiceActive ? s.broadcast.target_lufs : -60,
      vad_prob: Number(vadProb.toFixed(2)),
      lsnr_db: this.micLastVoiceActive ? 18.5 : 2.1,
      primary_speaker_prob: this.micLastVoiceActive ? 0.94 : 0.05,
      recording_test: this.micRecordingTest,
      playing_test: this.micPlayingTest,
      has_test_clip: this.micHasTestClip,
      test_clip_secs: Number(this.micTestClipSecs.toFixed(1)),
      route_status: this.micRouteStatus,
      latency_total_ms: lat.total,
      latency_input_ms: lat.input,
      latency_dsp_ms: lat.dsp,
      latency_algo_ms: lat.algo,
      latency_output_ms: lat.output,
      latency_health: lat.health,
      underrun_count: this.micUnderrunCount,
      backlog_trim_count: this.micBacklogTrimCount,
      recovering: false,
      recovery_count: this.micRecoveryCount,
      last_recovery_reason: this.micLastRecoveryReason,
    };
  }

  private computeMicLatency(): {
    input: number;
    dsp: number;
    algo: number;
    output: number;
    total: number;
    health: "healthy" | "warn" | "critical" | "recovering" | "stopped";
  } {
    if (!this.micRunning) {
      return { input: 0, dsp: 0, algo: 0, output: 0, total: 0, health: "stopped" };
    }
    const s = this.micProfile.settings;
    const lowLat = this.appSettings.ultra_low_latency;
    const baseCtxMs = this.micContext?.baseLatency ? this.micContext.baseLatency * 1000 : 0;
    const outCtxMs =
      this.micContext && "outputLatency" in this.micContext && typeof this.micContext.outputLatency === "number"
        ? this.micContext.outputLatency * 1000
        : 0;
    const jitter = Math.sin(this.micSynthPhase * 0.7) * 0.6;
    const input = Number((baseCtxMs > 0 ? Math.max(4, baseCtxMs) : (lowLat ? 10.2 : 16.5) + jitter * 0.4).toFixed(1));
    const dsp = Number((s.bypass ? 0.3 : 1.7 + Math.abs(jitter) * 0.35).toFixed(2));
    const algo = s.bypass
      ? 0
      : 3.0 + (s.ai_noise_canceling.enabled && s.ai_noise_canceling.mix > 0.01 ? (s.ai_noise_canceling.engine === "rnnoise" ? 10 : 20) : 0);
    const hasOut =
      Boolean(this.micProfile.selected_output) && this.micProfile.selected_output !== "None (Metering Only)";
    const output = hasOut
      ? Number((outCtxMs > 0 ? Math.max(8, outCtxMs) : (lowLat ? 24.5 : 38.0) + jitter * 0.5).toFixed(1))
      : 0;
    const total = Number((input + dsp + algo + output).toFixed(1));
    const health: "healthy" | "warn" | "critical" =
      total >= 95 || dsp >= 8.5 ? "critical" : total >= 68 || dsp >= 6 ? "warn" : "healthy";
    return { input, dsp, algo, output, total, health };
  }

  private buildCableOptions(): OutputCableOption[] {
    const micOut = this.micProfile.selected_output;
    const headset = "Speakers / Headphones (Browser Audio)";
    return this.knownOutputCables.map((name) => {
      const isHeadset = name === headset;
      const isMicCable = Boolean(micOut && name === micOut);
      const isRec = !isHeadset && !isMicCable;
      const display_label = isMicCable
        ? `${name} — [Used by AI Mic]`
        : isHeadset
        ? `${name} — [Your Headset]`
        : `🟢 ${name}`;
      return {
        cpal_name: name,
        display_label,
        is_recommended_cable: isRec,
        is_mic_cable: isMicCable,
        is_headset: isHeadset,
      };
    });
  }

  private getRouterState(): RouterState {
    return {
      strips: this.routerConfig.strips.map((s) => ({ ...s })),
      available_apps: this.availableApps.map((a) => ({
        ...a,
        assigned_strip: this.routerConfig.app_assignments[a.app_key] ?? null,
      })),
      monitor_master_volume: this.routerConfig.monitor_master_volume,
      stream_master_volume: this.routerConfig.stream_master_volume,
      monitor_master_muted: this.routerConfig.monitor_master_muted,
      stream_privacy_shield: this.routerConfig.stream_privacy_shield,
      preview_stream_in_headphones: this.previewStreamInHeadphones,
      auto_duck_enabled: this.routerConfig.auto_duck_enabled,
      obs_ws_port: this.routerConfig.obs_ws_port,
      monitor_device_name: "Speakers / Headphones (Browser Audio)",
      stream_output_device: this.routerConfig.stream_output_device,
      custom_cable_label: this.routerConfig.custom_cable_label,
      cable_options: this.buildCableOptions(),
      stream_cable_active: this.streamCableActive && Boolean(this.routerConfig.stream_output_device),
    };
  }

  private computeRouterMeters(): RouterMeterSnapshot {
    const t = Date.now() / 1000;
    const duckingActive = this.routerConfig.auto_duck_enabled && this.micLastVoiceActive;
    const stripDb: Record<string, number> = {};
    let streamPeak = -90;
    let vodPeak = -90;
    let activeTaps = 0;

    for (const strip of this.routerConfig.strips) {
      const assigned = this.availableApps.filter(
        (a) => (this.routerConfig.app_assignments[a.app_key] ?? null) === strip.id
      );
      activeTaps += assigned.length;
      if (assigned.length === 0) {
        stripDb[strip.id] = -90;
        continue;
      }
      const phaseOffset = strip.id === "game" ? 0 : strip.id === "voice" ? 1.7 : strip.id === "music" ? 3.1 : 4.5;
      const baseDb = -26 + Math.sin(t * 2.8 + phaseOffset) * 6 + Math.cos(t * 5.3 + phaseOffset) * 3;
      stripDb[strip.id] = Number(baseDb.toFixed(1));

      if (!this.routerConfig.stream_privacy_shield && !strip.stream_muted) {
        const duckFactor = strip.auto_duck && duckingActive ? 0.38 : 1.0;
        const gain = strip.stream_volume * this.routerConfig.stream_master_volume * duckFactor;
        const outDb = gain > 0.005 ? baseDb + 20 * Math.log10(gain) : -90;
        streamPeak = Math.max(streamPeak, outDb);
        if (strip.vod_enabled) {
          vodPeak = Math.max(vodPeak, outDb);
        }
      }
    }

    return {
      strip_db: stripDb,
      stream_master_db: Number(Math.max(-90, streamPeak).toFixed(1)),
      vod_master_db: Number(Math.max(-90, vodPeak).toFixed(1)),
      ducking_active: duckingActive,
      obs_live_clients: 1,
      obs_vod_clients: 1,
      active_app_taps: activeTaps,
      stream_cable_active: this.streamCableActive && Boolean(this.routerConfig.stream_output_device),
    };
  }

  private pushIncomingChatMessage(msg: ChatMessage): void {
    if (isChatMessageBlocked(msg, this.chatConfig)) {
      this.chatStatus = {
        ...this.chatStatus,
        blocked_count: (this.chatStatus.blocked_count ?? 0) + 1,
      };
      return;
    }
    if (this.recentMessages.some((m) => m.id === msg.id)) return;
    this.recentMessages = [...this.recentMessages.slice(-59), msg];
    this.emit("chat-message", msg);
  }

  private disconnectChatsInternal(): void {
    if (this.twitchWs) {
      try {
        this.twitchWs.close();
      } catch {
        // ignore
      }
      this.twitchWs = null;
    }
    if (this.kickWs) {
      try {
        this.kickWs.close();
      } catch {
        // ignore
      }
      this.kickWs = null;
    }
    this.chatStatus = {
      ...this.chatStatus,
      twitch_connected: false,
      yt_h_connected: false,
      yt_v_connected: false,
      kick_connected: false,
      last_error: null,
    };
  }

  private connectChatsInternal(cfg: ChatConfig): ChatStatus {
    this.chatConfig = { ...cfg };
    saveStorage(STORAGE_KEY_CHAT, this.chatConfig);
    this.emit("chat-config-updated", this.chatConfig);
    this.disconnectChatsInternal();

    const twChan = extractTwitchChannelSlug(cfg.twitch_channel);
    if (twChan && typeof WebSocket !== "undefined") {
      try {
        const ws = new WebSocket("wss://irc-ws.chat.twitch.tv:443");
        this.twitchWs = ws;
        ws.onopen = () => {
          ws.send("CAP REQ :twitch.tv/tags twitch.tv/commands");
          ws.send("PASS SCHMOOPIIE");
          ws.send("NICK justinfan73921");
          ws.send(`JOIN #${twChan}`);
          this.chatStatus = { ...this.chatStatus, twitch_connected: true, last_error: null };
        };
        ws.onmessage = (ev) => {
          const raw = typeof ev.data === "string" ? ev.data : "";
          for (const line of raw.split(/\r?\n/)) {
            if (line.startsWith("PING")) {
              ws.send("PONG :tmi.twitch.tv");
              continue;
            }
            const parsed = parseTwitchIrcLine(line);
            if (parsed) this.pushIncomingChatMessage(parsed);
          }
        };
        ws.onerror = () => {
          this.chatStatus = { ...this.chatStatus, twitch_connected: false, last_error: "Twitch WebSocket connection error" };
        };
        ws.onclose = () => {
          if (this.twitchWs === ws) {
            this.twitchWs = null;
            this.chatStatus = { ...this.chatStatus, twitch_connected: false };
          }
        };
      } catch (e) {
        this.chatStatus = {
          ...this.chatStatus,
          last_error: `Twitch connect error: ${e instanceof Error ? e.message : String(e)}`,
        };
      }
    }

    const kickId = cfg.kick_chatroom_id.replace(/\D/g, "");
    if (kickId && typeof WebSocket !== "undefined") {
      try {
        const ws = new WebSocket(
          "wss://ws-us2.pusher.com/app/32cbd69e4b950bf97679?protocol=7&client=js&version=8.4.0&flash=false"
        );
        this.kickWs = ws;
        ws.onopen = () => {
          ws.send(
            JSON.stringify({
              event: "pusher:subscribe",
              data: { auth: "", channel: `chatrooms.${kickId}.v2` },
            })
          );
          this.chatStatus = { ...this.chatStatus, kick_connected: true, last_error: null };
        };
        ws.onmessage = (ev) => {
          try {
            const parsed = JSON.parse(String(ev.data)) as { event?: string; data?: string };
            if (parsed.event === "pusher:ping") {
              ws.send(JSON.stringify({ event: "pusher:pong", data: {} }));
              return;
            }
            if (parsed.event === "App\\Events\\ChatMessageEvent" && typeof parsed.data === "string") {
              const data = JSON.parse(parsed.data) as {
                id?: string;
                content?: string;
                sender?: { username?: string; identity?: { color?: string } };
              };
              if (data.content) {
                this.pushIncomingChatMessage({
                  id: data.id || `kick-${Date.now()}`,
                  platform: "kick",
                  author: data.sender?.username || "KickUser",
                  color: data.sender?.identity?.color || "#53FC18",
                  text: data.content,
                  badges: ["KICK"],
                  timestamp: new Date().toISOString(),
                });
              }
            }
          } catch {
            // ignore malformed frames
          }
        };
        ws.onclose = () => {
          if (this.kickWs === ws) {
            this.kickWs = null;
            this.chatStatus = { ...this.chatStatus, kick_connected: false };
          }
        };
      } catch (e) {
        this.chatStatus = {
          ...this.chatStatus,
          last_error: `Kick WS error: ${e instanceof Error ? e.message : String(e)}`,
        };
      }
    } else if (cfg.kick_channel.trim()) {
      this.chatStatus = {
        ...this.chatStatus,
        last_error: "Browser sandbox: enter a numeric Kick Chatroom ID to connect directly over WebSocket.",
      };
    }

    if (cfg.yt_horizontal_url.trim() || cfg.yt_vertical_url.trim()) {
      this.chatStatus = {
        ...this.chatStatus,
        last_error:
          this.chatStatus.last_error ||
          "YouTube Innertube polling runs in the Windows desktop app (browser CORS restricts youtube.com). Live Twitch IRC, Kick WS, and Test Chat work live here!",
      };
    }

    return { ...this.chatStatus };
  }

  public async invoke<T>(cmd: string, args?: InvokeArgs): Promise<T> {
    const a = (args ?? {}) as Record<string, unknown>;

    switch (cmd) {
      case "get_flight_check": {
        const connectedChats =
          Number(this.chatStatus.twitch_connected) +
          Number(this.chatStatus.yt_h_connected) +
          Number(this.chatStatus.yt_v_connected) +
          Number(this.chatStatus.kick_connected);
        const lat = this.computeMicLatency();
        const res: FlightCheckStatus = {
          mic_running: this.micRunning,
          mic_muted: this.micMuted,
          hw_mic_locked: this.appSettings.lock_hw_mic_volume,
          hw_mic_pct: this.appSettings.hw_mic_target_pct,
          stream_cable_active: this.streamCableActive && Boolean(this.routerConfig.stream_output_device),
          ghost_hud_capture_hidden: this.chatConfig.hide_from_capture,
          connected_chats: connectedChats,
          latency_total_ms: lat.total,
          latency_health: lat.health,
          mic_recovering: false,
          recovery_count: this.micRecoveryCount,
          streamer_mode_active: this.streamerModeActive,
          discord_running: true,
          broadcast_app_running: false,
        };
        return res as T;
      }

      case "get_streamer_mode_status": {
        const hotkey = this.appSettings.streamer_mode_discord_hotkey || "Ctrl+Shift+Alt+F9";
        const syncEnabled = this.appSettings.streamer_mode_discord_sync !== false;
        const st: StreamerModeStatus = {
          active: this.streamerModeActive,
          discord_running: true,
          broadcast_app_running: false,
          discord_sync_enabled: syncEnabled,
          discord_synced: this.streamerModeActive && syncEnabled,
          discord_hotkey: hotkey,
          message: this.streamerModeActive ? "Streamer Mode active" : "Streamer Mode inactive",
        };
        return st as T;
      }

      case "set_streamer_mode":
      case "toggle_streamer_mode": {
        const next = cmd === "set_streamer_mode" ? Boolean(a.enabled) : !this.streamerModeActive;
        this.streamerModeActive = next;
        const hotkey = this.appSettings.streamer_mode_discord_hotkey || "Ctrl+Shift+Alt+F9";
        const syncEnabled = this.appSettings.streamer_mode_discord_sync !== false;
        if (next && !this.chatConfig.hide_from_capture) {
          this.chatConfig = { ...this.chatConfig, hide_from_capture: true };
          this.chatOverlay = { ...this.chatOverlay, hide_from_capture: true };
          saveStorage(STORAGE_KEY_CHAT, this.chatConfig);
          this.emit("chat-config-updated", this.chatConfig);
          this.emit("chat-overlay-state", this.chatOverlay);
        }
        const st: StreamerModeStatus = {
          active: next,
          discord_running: true,
          broadcast_app_running: false,
          discord_sync_enabled: syncEnabled,
          discord_synced: next && syncEnabled,
          discord_hotkey: hotkey,
          message: next
            ? syncEnabled
              ? `Streamer Mode ON — Discord Streamer Mode triggered (${hotkey})`
              : "Streamer Mode ON"
            : syncEnabled
            ? `Streamer Mode OFF — Discord Streamer Mode turned off (${hotkey})`
            : "Streamer Mode OFF",
        };
        this.emit("streamer-mode-changed", st);
        return st as T;
      }

      case "send_discord_keybind_after_delay": {
        const hotkey = this.appSettings.streamer_mode_discord_hotkey || "Ctrl+Shift+Alt+F9";
        const delaySecs = Math.max(0, Math.min(5, Number(a.delaySecs ?? a.delay_secs ?? 0)));
        if (delaySecs > 0) {
          await new Promise((resolve) => window.setTimeout(resolve, delaySecs * 1000));
        }
        return `Sent ${hotkey} (Web Sandbox preview — on Windows this injects directly into Discord).` as T;
      }

      case "toggle_mic_mute": {
        this.micMuted = !this.micMuted;
        this.applyWebAudioDspSettings();
        this.emit("mic-mute-changed", this.micMuted);
        return this.micMuted as T;
      }

      case "set_mic_muted": {
        this.micMuted = Boolean(a.muted);
        this.applyWebAudioDspSettings();
        this.emit("mic-mute-changed", this.micMuted);
        return this.micMuted as T;
      }

      case "get_app_settings":
        return { ...this.appSettings } as T;

      case "update_app_settings": {
        const next = a.settings as AppGlobalSettings;
        this.appSettings = { ...this.appSettings, ...next };
        saveStorage(STORAGE_KEY_APP, this.appSettings);
        this.emit("app-settings-updated", this.appSettings);
        return { ...this.appSettings } as T;
      }

      case "get_app_version_info": {
        const info: AppVersionInfo = {
          current_version: "0.1.0",
          current_build_tag: "v0.1.0-web-preview",
          current_build_number: null,
          repo_slug: "HrithikkShinde/streamer-kit-plus",
        };
        return info as T;
      }

      case "check_for_updates": {
        const resp = await fetch(
          "https://api.github.com/repos/HrithikkShinde/streamer-kit-plus/releases?per_page=15",
          { headers: { Accept: "application/vnd.github+json" } }
        );
        if (!resp.ok) {
          throw new Error(`GitHub Releases returned HTTP ${resp.status}`);
        }
        const raw = (await resp.json()) as Array<{
          tag_name: string;
          name?: string;
          body?: string;
          draft?: boolean;
          published_at?: string;
          assets?: Array<{
            name: string;
            browser_download_url: string;
            size: number;
            digest?: string | null;
          }>;
        }>;
        const parsed: ReleaseEntry[] = [];
        for (const r of raw) {
          if (r.draft) continue;
          if (r.tag_name.trim().toLowerCase() === "latest-build") continue;
          const asset = (r.assets ?? []).find(
            (as) =>
              /^streamerkit-setup-.*\.exe$/i.test(as.name) &&
              as.browser_download_url
                .toLowerCase()
                .startsWith("https://github.com/hrithikkshinde/streamer-kit-plus/releases/download/")
          );
          if (!asset) continue;
          const rawDigest = (asset.digest ?? "").trim();
          const strippedDigest = rawDigest.toLowerCase().startsWith("sha256:")
            ? rawDigest.slice(7).trim()
            : rawDigest;
          const assetSha256 = /^[0-9a-f]{64}$/i.test(strippedDigest)
            ? strippedDigest.toLowerCase()
            : null;
          const buildMatch = r.tag_name.match(/build[.-](\d+)/i);
          const buildNum = buildMatch ? Number(buildMatch[1]) : null;
          const semverMatch = r.tag_name.trim().match(/^v?(\d+\.\d+(?:\.\d+)?)/i);
          const cleanName = semverMatch
            ? buildNum !== null
              ? `v${semverMatch[1]} (Build ${buildNum})`
              : `v${semverMatch[1]}`
            : r.name?.trim() || r.tag_name;
          parsed.push({
            tag_name: r.tag_name,
            name: cleanName,
            published_at: r.published_at ?? "",
            notes: (r.body ?? "").trim(),
            asset_name: asset.name,
            asset_url: asset.browser_download_url,
            asset_size_bytes: asset.size,
            asset_sha256: assetSha256,
            build_number: buildNum,
            is_current: false,
            is_newer: false,
            is_older: false,
          });
        }
        parsed.sort((a, b) => {
          const ba = a.build_number ?? -1;
          const bb = b.build_number ?? -1;
          if (bb !== ba) return bb - ba;
          return b.published_at.localeCompare(a.published_at);
        });
        const releases = parsed.map((rel, idx) => ({
          ...rel,
          is_newer: idx === 0,
          is_older: idx > 0,
        }));
        const current: AppVersionInfo = {
          current_version: "0.1.0",
          current_build_tag: "v0.1.0 (Web Preview)",
          current_build_number: null,
          repo_slug: "HrithikkShinde/streamer-kit-plus",
        };
        const result: UpdateCheckResult = {
          current,
          update_available: releases.length > 0,
          latest: releases[0] ?? null,
          releases,
          checked_at: new Date().toISOString(),
        };
        return result as T;
      }

      case "install_release_version": {
        const tag = String(a.tagName ?? a.tag_name ?? "");
        return `In the installed Windows desktop app, clicking this downloads and runs StreamerKit-Setup for ${tag} automatically.` as T;
      }

      case "get_hw_mic_status": {
        const st: HwMicStatus = {
          device_name: this.micProfile.selected_input || SYNTH_MIC_DEVICE,
          volume_pct: this.appSettings.hw_mic_target_pct,
          is_windows_default: true,
          locked: this.appSettings.lock_hw_mic_volume,
          target_pct: this.appSettings.hw_mic_target_pct,
        };
        return st as T;
      }

      case "set_hw_mic_volume": {
        const pct = Math.max(10, Math.min(100, Number(a.volumePct ?? a.volume_pct ?? 80)));
        const lockVolume = a.lockVolume ?? a.lock_volume;
        this.appSettings = {
          ...this.appSettings,
          hw_mic_target_pct: pct,
          lock_hw_mic_volume: typeof lockVolume === "boolean" ? lockVolume : this.appSettings.lock_hw_mic_volume,
        };
        saveStorage(STORAGE_KEY_APP, this.appSettings);
        const st: HwMicStatus = {
          device_name: this.micProfile.selected_input || SYNTH_MIC_DEVICE,
          volume_pct: pct,
          is_windows_default: true,
          locked: this.appSettings.lock_hw_mic_volume,
          target_pct: pct,
        };
        return st as T;
      }

      case "hide_main_to_tray":
      case "open_sound_control_panel":
      case "open_external_link":
        return undefined as T;

      // --- Mic ---
      case "get_mic_presets":
        return this.allPresets() as T;

      case "get_mic_profile":
        return { ...this.micProfile, settings: { ...this.micProfile.settings } } as T;

      case "list_audio_devices": {
        const inputs: AudioDeviceInfo[] = [
          { name: BROWSER_LIVE_MIC, is_default: true },
          { name: SYNTH_MIC_DEVICE, is_default: false },
        ];
        if (typeof navigator !== "undefined" && navigator.mediaDevices?.enumerateDevices) {
          try {
            const devs = await navigator.mediaDevices.enumerateDevices();
            for (const d of devs) {
              if (d.kind === "audioinput" && d.label && !inputs.some((x) => x.name === d.label)) {
                inputs.push({ name: d.label, is_default: false });
              }
            }
          } catch {
            // ignore permission restriction
          }
        }
        const outputs: AudioDeviceInfo[] = [
          { name: BROWSER_MONITOR_OUT, is_default: false },
          { name: DEFAULT_OUTPUT_CABLE, is_default: true },
          { name: "None (Metering Only)", is_default: false },
        ];
        return [inputs, outputs] as T;
      }

      case "get_mic_meters":
        return this.computeMicMeters() as T;

      case "save_mic_profile_prefs": {
        this.micProfile = {
          ...this.micProfile,
          selected_input: String(a.selectedInput ?? a.selected_input ?? this.micProfile.selected_input),
          selected_output: String(a.selectedOutput ?? a.selected_output ?? this.micProfile.selected_output),
          auto_start_mic: Boolean(a.autoStartMic ?? a.auto_start_mic ?? this.micProfile.auto_start_mic),
          favorites: Array.isArray(a.favorites) ? (a.favorites as string[]) : this.micProfile.favorites,
        };
        saveStorage(STORAGE_KEY_MIC, this.micProfile);
        return undefined as T;
      }

      case "update_mic_settings": {
        const next = a.settings as MicDspSettings;
        const persist = a.persist !== false;
        this.micProfile = { ...this.micProfile, settings: { ...next } };
        if (persist) {
          saveStorage(STORAGE_KEY_MIC, this.micProfile);
        }
        this.applyWebAudioDspSettings();
        this.emit("mic-settings-updated", this.micProfile.settings);
        return { ...this.micProfile.settings } as T;
      }

      case "apply_mic_preset": {
        const pid = String(a.presetId ?? a.preset_id ?? "");
        const preset = this.allPresets().find((p) => p.id === pid);
        if (!preset) return null as T;
        this.micProfile = {
          ...this.micProfile,
          settings: {
            ...this.micProfile.settings,
            active_preset_id: preset.id,
            parametric_eq_enabled: preset.parametric_eq_enabled,
            filters: preset.filters.map((f) => ({ ...f })),
            noise_gate: { ...preset.noise_gate },
            compressor: { ...preset.compressor },
            noise_reduction: { ...preset.noise_reduction },
            ai_noise_canceling: { ...preset.ai_noise_canceling },
            aec_enabled: preset.aec_enabled,
          },
        };
        saveStorage(STORAGE_KEY_MIC, this.micProfile);
        this.applyWebAudioDspSettings();
        this.emit("mic-settings-updated", this.micProfile.settings);
        return { ...this.micProfile.settings } as T;
      }

      case "save_custom_mic_preset": {
        const name = String(a.name ?? "").trim();
        if (name) {
          const s = this.micProfile.settings;
          const id = `custom_${name.toLowerCase().replace(/[^a-z0-9]+/g, "_")}_${Date.now() % 10000}`;
          const custom: SonarMicPreset = {
            id,
            name,
            parametric_eq_enabled: s.parametric_eq_enabled,
            filters: s.filters.map((f) => ({ ...f })),
            noise_gate: { ...s.noise_gate },
            compressor: { ...s.compressor },
            noise_reduction: { ...s.noise_reduction },
            ai_noise_canceling: { ...s.ai_noise_canceling },
            aec_enabled: s.aec_enabled,
            is_custom: true,
          };
          this.micProfile = {
            ...this.micProfile,
            custom_presets: [...this.micProfile.custom_presets, custom],
            settings: { ...s, active_preset_id: id },
          };
          saveStorage(STORAGE_KEY_MIC, this.micProfile);
        }
        return this.allPresets() as T;
      }

      case "start_mic_engine":
        await this.startWebMic(
          (a.inputDevice ?? a.input_device) as string | null | undefined,
          (a.outputDevice ?? a.output_device) as string | null | undefined
        );
        return undefined as T;

      case "stop_mic_engine":
        await this.stopWebMic();
        return undefined as T;

      case "reset_mic_latency_stats":
        this.micUnderrunCount = 0;
        this.micBacklogTrimCount = 0;
        return undefined as T;

      case "resync_audio_engines": {
        this.micUnderrunCount = 0;
        this.micBacklogTrimCount = 0;
        if (this.micRunning) {
          this.micRecoveryCount += 1;
          this.micLastRecoveryReason = "Recovered mic automatically (manual resync)";
        }
        const msg = this.micRunning
          ? "Recovered mic automatically (manual resync)"
          : "Audio Router outputs resynced cleanly.";
        const ev: AudioRecoveryEvent = {
          kind: "recovered",
          message: msg,
          timestamp: new Date().toISOString(),
          recovery_count: this.micRecoveryCount,
        };
        this.emit("audio-recovery-event", ev);
        this.emit("audio-devices-changed", undefined);
        return msg as T;
      }

      case "start_mic_test_record":
        this.startTestRecordInternal();
        return undefined as T;

      case "stop_mic_test_record":
        this.stopTestRecordInternal();
        return undefined as T;

      case "toggle_mic_test_playback":
        return this.toggleTestPlaybackInternal() as T;

      // --- Router ---
      case "get_router_state_instant":
      case "refresh_audio_router":
        return this.getRouterState() as T;

      case "get_router_audio_urls": {
        const base = typeof window !== "undefined" ? window.location.origin : "http://127.0.0.1:17890";
        return [
          `${base}/overlay/stream-audio`,
          `${base}/overlay/vod-audio`,
          `${base}/overlay/music-audio`,
        ] as T;
      }

      case "get_router_meters":
        return this.computeRouterMeters() as T;

      case "update_router_strip": {
        const strip = a.strip as StripConfig;
        const persist = a.persist !== false;
        this.routerConfig = {
          ...this.routerConfig,
          strips: this.routerConfig.strips.map((s) => (s.id === strip.id ? { ...strip } : s)),
        };
        if (persist) {
          saveStorage(STORAGE_KEY_ROUTER, this.routerConfig);
        }
        return this.getRouterState() as T;
      }

      case "assign_router_app": {
        const key = String(a.appKey ?? a.app_key ?? "").trim().toLowerCase();
        const stripId = (a.stripId ?? a.strip_id ?? null) as string | null;
        const nextAssignments = { ...this.routerConfig.app_assignments };
        if (stripId) {
          nextAssignments[key] = stripId;
        } else {
          delete nextAssignments[key];
        }
        this.routerConfig = { ...this.routerConfig, app_assignments: nextAssignments };
        saveStorage(STORAGE_KEY_ROUTER, this.routerConfig);
        return this.getRouterState() as T;
      }

      case "update_router_master": {
        const persist = a.persist !== false;
        this.routerConfig = {
          ...this.routerConfig,
          monitor_master_volume: Number(a.monitorMasterVolume ?? a.monitor_master_volume ?? 1),
          stream_master_volume: Number(a.streamMasterVolume ?? a.stream_master_volume ?? 1),
          monitor_master_muted: Boolean(a.monitorMasterMuted ?? a.monitor_master_muted ?? false),
          stream_privacy_shield: Boolean(a.streamPrivacyShield ?? a.stream_privacy_shield ?? false),
          auto_duck_enabled: Boolean(a.autoDuckEnabled ?? a.auto_duck_enabled ?? true),
        };
        this.previewStreamInHeadphones = Boolean(
          a.previewStreamInHeadphones ?? a.preview_stream_in_headphones ?? this.previewStreamInHeadphones
        );
        if (persist) {
          saveStorage(STORAGE_KEY_ROUTER, this.routerConfig);
        }
        return this.getRouterState() as T;
      }

      case "set_router_stream_cable": {
        const deviceName = String(a.deviceName ?? a.device_name ?? "");
        const customLabel = (a.customLabel ?? a.custom_label) as string | undefined;
        this.routerConfig = {
          ...this.routerConfig,
          stream_output_device: deviceName,
          custom_cable_label: customLabel?.trim() || this.routerConfig.custom_cable_label,
        };
        saveStorage(STORAGE_KEY_ROUTER, this.routerConfig);
        return this.getRouterState() as T;
      }

      case "install_bundled_stream_driver": {
        const label = String(a.customName ?? a.custom_name ?? "Stream Audio").trim() || "Stream Audio";
        const cableName = `${label} (Streamer Kit)`;
        if (!this.knownOutputCables.includes(cableName)) {
          this.knownOutputCables = [cableName, ...this.knownOutputCables];
        }
        this.routerConfig = {
          ...this.routerConfig,
          stream_output_device: cableName,
          custom_cable_label: label,
        };
        saveStorage(STORAGE_KEY_ROUTER, this.routerConfig);
        return this.getRouterState() as T;
      }

      case "repair_virtual_cable_audio":
        return "48,000 Hz stereo sync verified (Web Sandbox mode — on Windows this locks both Render & Capture endpoints to bit-perfect 48 kHz)." as T;

      case "rename_stream_cable_windows": {
        const oldName = String(a.selectedDeviceName ?? a.selected_device_name ?? "");
        const newLabel = String(a.newCustomName ?? a.new_custom_name ?? "").trim();
        if (!newLabel) throw new Error("Enter a cable name first.");
        const renamed = `${newLabel} (Streamer Kit)`;
        this.knownOutputCables = this.knownOutputCables.map((c) => (c === oldName ? renamed : c));
        this.routerConfig = {
          ...this.routerConfig,
          stream_output_device: renamed,
          custom_cable_label: newLabel,
        };
        saveStorage(STORAGE_KEY_ROUTER, this.routerConfig);
        return `Renamed virtual cable to "${renamed}"` as T;
      }

      case "auto_setup_obs_audio":
        return "OBS WebSocket auto-setup runs against local OBS Studio (127.0.0.1:4455) in the Windows desktop app." as T;

      // --- Chat ---
      case "get_chat_config":
        return { ...this.chatConfig } as T;

      case "get_chat_status":
        return { ...this.chatStatus } as T;

      case "get_chat_overlay_state":
        return { ...this.chatOverlay } as T;

      case "get_recent_chat_messages":
        return [...this.recentMessages] as T;

      case "get_overlay_urls":
        return [
          "http://127.0.0.1:17890/overlay/chat",
          "http://127.0.0.1:17890/overlay/now-playing",
        ] as T;

      case "update_chat_config": {
        const next = a.config as ChatConfig;
        this.chatConfig = { ...this.chatConfig, ...next };
        this.chatOverlay = { ...this.chatOverlay, hide_from_capture: this.chatConfig.hide_from_capture };
        saveStorage(STORAGE_KEY_CHAT, this.chatConfig);
        this.emit("chat-config-updated", this.chatConfig);
        this.emit("chat-overlay-state", this.chatOverlay);
        return { ...this.chatConfig } as T;
      }

      case "connect_chats":
        return this.connectChatsInternal(a.config as ChatConfig) as T;

      case "disconnect_chats":
        this.disconnectChatsInternal();
        return { ...this.chatStatus } as T;

      case "set_chat_overlay_visible": {
        this.chatOverlay = { ...this.chatOverlay, visible: Boolean(a.visible) };
        this.emit("chat-overlay-state", this.chatOverlay);
        return { ...this.chatOverlay } as T;
      }

      case "set_chat_overlay_clickthrough": {
        this.chatOverlay = { ...this.chatOverlay, clickthrough: Boolean(a.clickthrough) };
        this.emit("chat-overlay-state", this.chatOverlay);
        return { ...this.chatOverlay } as T;
      }

      case "trigger_chat_peek": {
        if (this.peekTimer !== null) window.clearTimeout(this.peekTimer);
        this.chatOverlay = { ...this.chatOverlay, visible: true, peeking: true };
        this.emit("chat-overlay-state", this.chatOverlay);
        this.peekTimer = window.setTimeout(() => {
          this.chatOverlay = { ...this.chatOverlay, peeking: false };
          this.emit("chat-overlay-state", this.chatOverlay);
          this.peekTimer = null;
        }, 10000);
        return { ...this.chatOverlay } as T;
      }

      case "send_test_chat_messages": {
        const tag = this.chatConfig.streamer_name?.trim() || "Streamer";
        const samples: ChatMessage[] = [
          {
            id: `test-${Date.now()}-1`,
            platform: "twitch",
            author: "AlexFPS",
            color: "#9146FF",
            text: `Audio sounds super crisp today @${tag} PogChamp`,
            badges: ["subscriber"],
            timestamp: new Date().toISOString(),
          },
          {
            id: `test-${Date.now()}-2`,
            platform: "yt-h",
            author: "MayaStreams",
            color: "#FACC15",
            text: "[$5.00] Keep crushing these ranked matches!",
            badges: ["YT-H", "SUPERCHAT"],
            timestamp: new Date().toISOString(),
          },
          {
            id: `test-${Date.now()}-3`,
            platform: "kick",
            author: "KieranGG",
            color: "#53FC18",
            text: "W clutch!! What mic preset is that?",
            badges: ["KICK"],
            timestamp: new Date().toISOString(),
          },
        ];
        samples.forEach((m, idx) => {
          window.setTimeout(() => this.pushIncomingChatMessage(m), idx * 450);
        });
        return undefined as T;
      }

      case "clear_chat_messages": {
        this.recentMessages = [];
        this.emit("chat-cleared", null);
        return undefined as T;
      }

      // --- Music ---
      case "get_now_playing":
        return this.getFilteredNowPlaying() as T;

      case "get_media_config":
        return { ...this.mediaConfig } as T;

      case "update_media_config": {
        const next = a.config as MediaConfig;
        this.mediaConfig = { ...this.mediaConfig, ...next };
        saveStorage(STORAGE_KEY_MEDIA, this.mediaConfig);
        this.emit("media-config-updated", this.mediaConfig);
        this.emit("media-update", this.getFilteredNowPlaying());
        return { ...this.mediaConfig } as T;
      }

      case "web_toggle_now_playing": {
        this.nowPlaying = { ...this.nowPlaying, is_playing: !this.nowPlaying.is_playing };
        const filtered = this.getFilteredNowPlaying();
        this.emit("media-update", filtered);
        return filtered as T;
      }

      case "web_next_demo_track": {
        this.trackIdx = (this.trackIdx + 1) % DEMO_TRACKS.length;
        this.nowPlaying = { ...DEMO_TRACKS[this.trackIdx], position_secs: 18 };
        const filtered = this.getFilteredNowPlaying();
        this.emit("media-update", filtered);
        return filtered as T;
      }

      // --- Unified Bot, Rewards, Stream Control & Full Backup ---
      case "get_bot_snapshot":
        return this.botEngine.getSnapshot(this.twitchStatus, this.youtubeStatus) as T;

      case "update_bot_config": {
        const nextCfg = a.config as BotConfig;
        this.botEngine.updateConfig(nextCfg);
        saveStorage(STORAGE_KEY_BOT, this.botEngine.config);
        this.emit("bot-updated", null);
        return this.botEngine.getSnapshot(this.twitchStatus, this.youtubeStatus) as T;
      }

      case "save_bot_obs_password":
        return (String(a.password ?? "").trim()
          ? "OBS WebSocket password encrypted locally (Windows DPAPI on Desktop)."
          : "OBS WebSocket password cleared.") as T;

      case "simulate_bot_chat": {
        const role = String(a.role ?? "everyone").toLowerCase();
        const badges =
          role === "broadcaster"
            ? ["broadcaster"]
            : role === "mod"
            ? ["mod"]
            : role === "vip"
            ? ["vip"]
            : role === "sub"
            ? ["subscriber"]
            : [];
        const msg: ChatMessage = {
          id: `sim-${Date.now()}`,
          platform: String(a.platform ?? "twitch"),
          author: String(a.author ?? "TestViewer").trim() || "TestViewer",
          color: "#818cf8",
          text: String(a.text ?? ""),
          badges,
          timestamp: new Date().toISOString(),
        };
        const res = this.botEngine.handleChatMessage(
          msg,
          this.getFilteredNowPlaying(),
          this.chatConfig.streamer_name || ""
        );
        this.executeSandboxBotAction(res);
        saveStorage(STORAGE_KEY_BOT, this.botEngine.config);
        saveStorage(STORAGE_KEY_LOYALTY, this.botEngine.loyalty);
        this.emit("bot-updated", null);
        return res as T;
      }

      case "trigger_bot_reward_test": {
        const rewardId = String(a.rewardId ?? a.reward_id ?? "");
        const testUser = String(a.testUser ?? a.test_user ?? "TestViewer");
        const testInput = String(a.testInput ?? a.test_input ?? "Hello from Streamer Kit!");
        const res = this.botEngine.triggerRewardTest(
          rewardId,
          testUser,
          testInput,
          this.getFilteredNowPlaying()
        );
        this.executeSandboxBotAction(res);
        this.emit("bot-updated", null);
        return res as T;
      }

      case "adjust_viewer_points": {
        const username = String(a.username ?? "");
        const delta = Number(a.delta ?? 0);
        const platform = String(a.platform ?? "twitch");
        const bal = this.botEngine.adjustPoints(username, delta, platform);
        saveStorage(STORAGE_KEY_LOYALTY, this.botEngine.loyalty);
        this.emit("bot-updated", null);
        return bal as T;
      }

      case "reset_bot_counters": {
        this.botEngine.resetCounters();
        saveStorage(STORAGE_KEY_BOT, this.botEngine.config);
        this.emit("bot-updated", null);
        return this.botEngine.getSnapshot(this.twitchStatus, this.youtubeStatus) as T;
      }

      case "get_twitch_auth_status":
        return { ...this.twitchStatus } as T;

      case "twitch_start_device_auth": {
        const clientId = String(a.clientId ?? a.client_id ?? "").trim();
        if (clientId.length < 10) {
          throw new Error("Enter a Twitch Client ID (10+ characters) to start Device Code Flow.");
        }
        return {
          device_code: `demo-dev-${Date.now()}`,
          user_code: "SKIT-2026",
          verification_uri: "https://www.twitch.tv/activate",
          expires_in: 1800,
          interval: 3,
        } as T;
      }

      case "twitch_poll_device_auth": {
        const clientId = String(a.clientId ?? a.client_id ?? "").trim();
        this.twitchStatus = {
          connected: true,
          client_id: clientId,
          user_id: "demo-1001",
          login: this.demoChannelInfo.broadcaster_login,
          display_name: this.demoChannelInfo.broadcaster_name,
          eventsub_connected: true,
          last_error: null,
        };
        this.emit("bot-updated", null);
        return { ...this.twitchStatus } as T;
      }

      case "twitch_disconnect": {
        this.twitchStatus = {
          connected: false,
          client_id: "",
          user_id: "",
          login: "",
          display_name: "",
          eventsub_connected: false,
          last_error: null,
        };
        this.emit("bot-updated", null);
        return { ...this.twitchStatus } as T;
      }

      case "twitch_get_channel_info":
        return { ...this.demoChannelInfo } as T;

      case "twitch_search_categories": {
        const q = String(a.query ?? "").trim().toLowerCase();
        const catalog: TwitchCategoryOption[] = [
          { id: "509658", name: "Just Chatting", box_art_url: "" },
          { id: "516575", name: "VALORANT", box_art_url: "" },
          { id: "32399", name: "Counter-Strike 2", box_art_url: "" },
          { id: "21779", name: "League of Legends", box_art_url: "" },
          { id: "27471", name: "Minecraft", box_art_url: "" },
          { id: "32982", name: "Grand Theft Auto V", box_art_url: "" },
          { id: "511224", name: "Apex Legends", box_art_url: "" },
          { id: "33214", name: "Fortnite", box_art_url: "" },
        ];
        return catalog.filter((c) => !q || c.name.toLowerCase().includes(q)) as T;
      }

      case "twitch_update_channel_info": {
        const title = String(a.title ?? "").trim();
        const gameId = String(a.gameId ?? a.game_id ?? "").trim();
        if (title) this.demoChannelInfo = { ...this.demoChannelInfo, title };
        if (gameId) {
          const map: Record<string, string> = {
            "509658": "Just Chatting",
            "516575": "VALORANT",
            "32399": "Counter-Strike 2",
            "21779": "League of Legends",
            "27471": "Minecraft",
            "32982": "Grand Theft Auto V",
            "511224": "Apex Legends",
            "33214": "Fortnite",
          };
          this.demoChannelInfo = {
            ...this.demoChannelInfo,
            game_id: gameId,
            game_name: map[gameId] || gameId,
          };
        }
        return undefined as T;
      }

      case "twitch_list_custom_rewards":
        return [...this.demoTwitchRewards] as T;

      case "twitch_sync_reward": {
        const rewardId = String(a.rewardId ?? a.reward_id ?? "");
        const rew = this.botEngine.config.rewards.find((r) => r.id === rewardId);
        if (!rew) throw new Error("Reward not found.");
        const tid = rew.twitch_reward_id || `tw-rew-${Date.now()}`;
        const synced: TwitchCustomReward = {
          id: tid,
          title: rew.title,
          cost: rew.cost,
          prompt: rew.prompt,
          is_enabled: rew.enabled,
          is_paused: Boolean(rew.is_paused),
          is_user_input_required: rew.require_input,
          global_cooldown_seconds: rew.cooldown_secs,
          max_per_stream: rew.max_per_stream ?? 0,
          max_per_user_per_stream: rew.max_per_user_per_stream ?? 0,
          background_color: rew.background_color,
        };
        rew.twitch_reward_id = tid;
        this.demoTwitchRewards = [
          ...this.demoTwitchRewards.filter((x) => x.id !== tid),
          synced,
        ];
        saveStorage(STORAGE_KEY_BOT, this.botEngine.config);
        this.emit("bot-updated", null);
        return synced as T;
      }

      case "twitch_import_rewards": {
        this.botEngine.importTwitchRewards(this.demoTwitchRewards);
        saveStorage(STORAGE_KEY_BOT, this.botEngine.config);
        this.emit("bot-updated", null);
        return this.botEngine.getSnapshot(this.twitchStatus, this.youtubeStatus) as T;
      }

      case "twitch_delete_reward": {
        const rewardId = String(a.rewardId ?? a.reward_id ?? "");
        const tid = String(a.twitchRewardId ?? a.twitch_reward_id ?? "");
        this.demoTwitchRewards = this.demoTwitchRewards.filter((x) => x.id !== tid);
        const rew = this.botEngine.config.rewards.find((r) => r.id === rewardId);
        if (rew) rew.twitch_reward_id = null;
        saveStorage(STORAGE_KEY_BOT, this.botEngine.config);
        this.emit("bot-updated", null);
        return undefined as T;
      }

      case "twitch_send_test_message":
        return undefined as T;

      case "get_youtube_auth_status":
        return { ...this.youtubeStatus } as T;

      case "youtube_connect_oauth": {
        const clientId = String(a.clientId ?? a.client_id ?? "").trim();
        if (clientId.length < 16) {
          throw new Error(
            "Enter a valid Google OAuth Desktop Client ID (ends with .apps.googleusercontent.com)."
          );
        }
        this.youtubeStatus = {
          connected: true,
          client_id: clientId,
          channel_id: "UC_demo_streamerkit",
          channel_title: this.chatConfig.streamer_name?.trim() || "StreamerKit YT",
          quota_used_today: 51,
          quota_daily_limit: 10000,
          last_error: null,
        };
        this.emit("bot-updated", null);
        return { ...this.youtubeStatus } as T;
      }

      case "youtube_disconnect": {
        this.youtubeStatus = { ...DEFAULT_YOUTUBE_STATUS };
        this.emit("bot-updated", null);
        return { ...this.youtubeStatus } as T;
      }

      case "youtube_list_broadcasts":
        return this.youtubeStatus.connected ? ([...this.demoYouTubeBroadcasts] as T) : ([] as T);

      case "youtube_update_broadcast": {
        const bid = String(a.broadcastId ?? a.broadcast_id ?? "").trim();
        const title = String(a.title ?? "").trim();
        const description = a.description !== undefined && a.description !== null ? String(a.description) : undefined;
        if (!bid || !title) {
          throw new Error("Select a YouTube broadcast and enter a title.");
        }
        this.demoYouTubeBroadcasts = this.demoYouTubeBroadcasts.map((b) =>
          b.id === bid
            ? { ...b, title, description: description !== undefined ? description : b.description }
            : b
        );
        this.youtubeStatus = {
          ...this.youtubeStatus,
          quota_used_today: Math.min(10000, this.youtubeStatus.quota_used_today + 51),
        };
        this.emit("bot-updated", null);
        return undefined as T;
      }

      case "youtube_send_test_message": {
        if (!this.youtubeStatus.connected) {
          throw new Error("Connect YouTube first.");
        }
        this.youtubeStatus = {
          ...this.youtubeStatus,
          quota_used_today: Math.min(10000, this.youtubeStatus.quota_used_today + 50),
        };
        this.emit("bot-updated", null);
        return undefined as T;
      }

      case "export_full_backup": {
        const bundle = {
          schema_version: 1,
          exported_at: new Date().toISOString(),
          app_version: "1.0.0",
          app_settings: this.appSettings,
          mic_profile: this.micProfile,
          router_config: this.routerConfig,
          chat_config: this.chatConfig,
          media_config: this.mediaConfig,
          bot_config: this.botEngine.config,
          loyalty_balances: this.botEngine.loyalty,
        };
        return JSON.stringify(bundle, null, 2) as T;
      }

      case "import_full_backup": {
        const raw = String(a.backupJson ?? a.backup_json ?? "");
        const obj = validateBackupBundleJson(raw);
        if (obj.app_settings) {
          this.appSettings = { ...this.appSettings, ...(obj.app_settings as AppGlobalSettings) };
          saveStorage(STORAGE_KEY_APP, this.appSettings);
        }
        if (obj.mic_profile) {
          this.micProfile = obj.mic_profile as PersistedMicProfile;
          saveStorage(STORAGE_KEY_MIC, this.micProfile);
        }
        if (obj.router_config) {
          this.routerConfig = obj.router_config as RouterStoredConfig;
          saveStorage(STORAGE_KEY_ROUTER, this.routerConfig);
        }
        if (obj.chat_config) {
          this.chatConfig = obj.chat_config as ChatConfig;
          saveStorage(STORAGE_KEY_CHAT, this.chatConfig);
        }
        if (obj.media_config) {
          this.mediaConfig = obj.media_config as MediaConfig;
          saveStorage(STORAGE_KEY_MEDIA, this.mediaConfig);
        }
        if (obj.bot_config) {
          this.botEngine.updateConfig(obj.bot_config as BotConfig);
          saveStorage(STORAGE_KEY_BOT, this.botEngine.config);
        }
        if (obj.loyalty_balances && typeof obj.loyalty_balances === "object") {
          this.botEngine.loyalty = obj.loyalty_balances as Record<string, ViewerBalance>;
          saveStorage(STORAGE_KEY_LOYALTY, this.botEngine.loyalty);
        }
        this.emit("app-settings-updated", null);
        this.emit("bot-updated", null);
        return `Restored Streamer Kit backup (exported ${String(obj.exported_at || "unknown")}).` as T;
      }

      case "save_backup_to_folder": {
        const folder = String(a.folderPath ?? a.folder_path ?? this.botEngine.config.auto_backup_folder ?? "").trim();
        if (!folder) {
          throw new Error("Enter your Google Drive / OneDrive sync folder path first.");
        }
        return `${folder.replace(/[\\/]+$/, "")}\\streamer-kit-backup.json (saved in Desktop app; use Download .json in browser preview)` as T;
      }

      default:
        throw new Error(`Unsupported command in Web Sandbox: ${cmd}`);
    }
  }
}

let singleton: WebSandboxRuntime | null = null;

export function getWebSandboxRuntime(): WebSandboxRuntime {
  if (!singleton) {
    singleton = new WebSandboxRuntime();
  }
  return singleton;
}
