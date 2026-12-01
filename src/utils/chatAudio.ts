import type { ChatConfig, ChatMessage } from "../types";

let sharedAudioCtx: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  try {
    if (!sharedAudioCtx || sharedAudioCtx.state === "closed") {
      sharedAudioCtx = new AudioContext();
    }
    if (sharedAudioCtx.state === "suspended") {
      sharedAudioCtx.resume().catch(() => {});
    }
    return sharedAudioCtx;
  } catch {
    return null;
  }
}

// Unlock WebAudio on first user click so background tray chimes always work
if (typeof window !== "undefined") {
  const unlock = () => {
    getAudioContext();
    window.removeEventListener("pointerdown", unlock);
    window.removeEventListener("keydown", unlock);
  };
  window.addEventListener("pointerdown", unlock, { once: true });
  window.addEventListener("keydown", unlock, { once: true });
}

export function playMuteBeep(muted: boolean) {
  const ctx = getAudioContext();
  if (!ctx) return;
  const now = ctx.currentTime;
  try {
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    if (muted) {
      // Descending double-tone = MIC MUTED
      osc.frequency.setValueAtTime(620, now);
      osc.frequency.setValueAtTime(420, now + 0.06);
    } else {
      // Ascending double-tone = MIC LIVE
      osc.frequency.setValueAtTime(440, now);
      osc.frequency.setValueAtTime(660, now + 0.06);
    }
    gain.gain.setValueAtTime(0.14, now);
    gain.gain.exponentialRampToValueAtTime(0.001, now + 0.14);
    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.15);
  } catch {
    // ignore audio errors
  }
}

export function playHeadphoneChime(
  style: string = "soft_pop",
  volume: number = 0.45,
  platform: string = "twitch"
) {
  const ctx = getAudioContext();
  if (!ctx) return;

  const now = ctx.currentTime;
  const clampedVol = Math.max(0.02, Math.min(1.0, volume));

  try {
    if (style === "crystal_tick") {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(920, now);
      osc.frequency.exponentialRampToValueAtTime(1380, now + 0.08);
      gain.gain.setValueAtTime(clampedVol * 0.22, now);
      gain.gain.exponentialRampToValueAtTime(0.0008, now + 0.15);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now);
      osc.stop(now + 0.16);
      return;
    }

    if (style === "platform_tone") {
      const freqs: Record<string, [number, number]> = {
        twitch: [440, 659.25], // A4 -> E5
        "yt-h": [523.25, 659.25], // C5 -> E5
        "yt-v": [587.33, 783.99], // D5 -> G5
        kick: [493.88, 739.99], // B4 -> F#5
      };
      const [f1, f2] = freqs[platform] ?? [440, 660];
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "triangle";
      osc.frequency.setValueAtTime(f1, now);
      osc.frequency.setValueAtTime(f2, now + 0.055);
      gain.gain.setValueAtTime(clampedVol * 0.2, now);
      gain.gain.exponentialRampToValueAtTime(0.0008, now + 0.17);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now);
      osc.stop(now + 0.18);
      return;
    }

    // Default: "soft_pop" — warm low-fatigue ear-candy bubble pop that never masks FPS footsteps
    const osc = ctx.createOscillator();
    const filter = ctx.createBiquadFilter();
    const gain = ctx.createGain();

    osc.type = "sine";
    osc.frequency.setValueAtTime(290, now);
    osc.frequency.exponentialRampToValueAtTime(540, now + 0.065);

    filter.type = "lowpass";
    filter.frequency.setValueAtTime(1100, now);

    gain.gain.setValueAtTime(0.001, now);
    gain.gain.linearRampToValueAtTime(clampedVol * 0.32, now + 0.01);
    gain.gain.exponentialRampToValueAtTime(0.0008, now + 0.095);

    osc.connect(filter);
    filter.connect(gain);
    gain.connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.105);
  } catch {
    // ignore audio context errors
  }
}

export function playBotSoundAlert(soundKey: string = "chime", volume: number = 0.55): void {
  const ctx = getAudioContext();
  if (!ctx) return;

  const now = ctx.currentTime;
  const vol = Math.max(0.05, Math.min(1.0, volume));
  const key = soundKey.trim().toLowerCase();

  try {
    const playTone = (
      type: OscillatorType,
      freq: number,
      startOffset: number,
      duration: number,
      peakGain: number
    ) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = type;
      osc.frequency.setValueAtTime(freq, now + startOffset);
      gain.gain.setValueAtTime(0.0008, now + startOffset);
      gain.gain.linearRampToValueAtTime(vol * peakGain, now + startOffset + 0.012);
      gain.gain.exponentialRampToValueAtTime(0.0008, now + startOffset + duration);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now + startOffset);
      osc.stop(now + startOffset + duration + 0.01);
    };

    if (key === "fanfare") {
      // Celebratory 4-note triad arpeggio (great for "1st !" redemption)
      playTone("triangle", 523.25, 0.0, 0.14, 0.28); // C5
      playTone("triangle", 659.25, 0.09, 0.14, 0.28); // E5
      playTone("triangle", 783.99, 0.18, 0.14, 0.3); // G5
      playTone("triangle", 1046.5, 0.27, 0.32, 0.34); // C6
      return;
    }

    if (key === "hype") {
      // Punchy ascending synth chord burst
      playTone("sawtooth", 392.0, 0.0, 0.12, 0.14);
      playTone("sawtooth", 587.33, 0.07, 0.14, 0.16);
      playTone("triangle", 880.0, 0.14, 0.26, 0.28);
      return;
    }

    if (key === "retro") {
      // 8-bit coin/power-up double jump
      playTone("square", 987.77, 0.0, 0.08, 0.14); // B5
      playTone("square", 1318.51, 0.075, 0.22, 0.16); // E6
      return;
    }

    // Default: "chime" — warm studio bell
    playTone("sine", 659.25, 0.0, 0.18, 0.26);
    playTone("sine", 987.77, 0.08, 0.28, 0.24);
  } catch {
    // ignore Web Audio errors
  }
}

/**
 * Strict visual highlight check: ONLY true when the streamer is directly @mentioned
 * or when a paid SUPERCHAT arrives (never highlights ordinary subscribers or bots!).
 */
export function isDirectMentionOrSuperChat(msg: ChatMessage, streamerName: string): boolean {
  if (msg.badges.some((b) => b.toLowerCase() === "superchat")) {
    return true;
  }
  const cleanTag = streamerName.trim().replace(/^@+/, "").toLowerCase();
  const target = cleanTag || "streamer";
  const escaped = target.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const mentionRegex = new RegExp(`(^|\\s)@${escaped}\\b`, "i");
  return mentionRegex.test(msg.text);
}

export function isMessageMentionOrPriority(msg: ChatMessage, streamerName: string): boolean {
  if (isDirectMentionOrSuperChat(msg, streamerName)) {
    return true;
  }
  const priorityBadges = ["superchat", "vip", "moderator", "broadcaster"];
  return msg.badges.some((b) => priorityBadges.includes(b.toLowerCase()));
}

/**
 * Ensures dark Twitch/Kick user colors (like #000080 or #1a1a1a) stay crisp & readable on dark backgrounds.
 */
export function ensureReadableAuthorColor(hex?: string): string {
  const trimmed = hex?.trim();
  if (!trimmed || !/^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(trimmed)) {
    return "#a5b4fc";
  }
  let r: number, g: number, b: number;
  if (trimmed.length === 7) {
    r = parseInt(trimmed.slice(1, 3), 16);
    g = parseInt(trimmed.slice(3, 5), 16);
    b = parseInt(trimmed.slice(5, 7), 16);
  } else {
    r = parseInt(trimmed[1] + trimmed[1], 16);
    g = parseInt(trimmed[2] + trimmed[2], 16);
    b = parseInt(trimmed[3] + trimmed[3], 16);
  }
  const lum = 0.299 * r + 0.587 * g + 0.114 * b;
  if (lum < 85) {
    const boost = 105 - lum;
    const nr = Math.min(255, Math.round(r + boost));
    const ng = Math.min(255, Math.round(g + boost));
    const nb = Math.min(255, Math.round(b + boost));
    return `rgb(${nr}, ${ng}, ${nb})`;
  }
  return trimmed;
}

function sanitizeTextForTts(raw: string, maxChars: number): string {
  // Replace URLs with "link"
  let cleaned = raw.replace(/https?:\/\/\S+/gi, "link");
  // Collapse excessive repeated characters (e.g. "WWWWWWWW" -> "WWW")
  cleaned = cleaned.replace(/(.)\1{4,}/g, "$1$1$1");
  cleaned = cleaned.trim();
  if (!cleaned) return "";
  if (cleaned.length > maxChars) {
    cleaned = cleaned.slice(0, maxChars).trim() + "...";
  }
  return cleaned;
}

let ttsGeneration = 0;
const activeUtterances = new Set<SpeechSynthesisUtterance>();
let cachedVoices: SpeechSynthesisVoice[] = [];

if (typeof window !== "undefined" && "speechSynthesis" in window) {
  const refreshVoices = () => {
    cachedVoices = window.speechSynthesis.getVoices();
  };
  refreshVoices();
  window.speechSynthesis.addEventListener?.("voiceschanged", refreshVoices);
}

export function stopWhisperTts() {
  if (typeof window !== "undefined" && "speechSynthesis" in window) {
    ttsGeneration += 1;
    activeUtterances.clear();
    window.speechSynthesis.cancel();
  }
}

export function speakPrivateWhisperTts(msg: ChatMessage, cfg: ChatConfig, forceTest = false) {
  if (typeof window === "undefined" || !("speechSynthesis" in window)) return;
  if (!forceTest && !cfg.tts_enabled) return;

  if (!forceTest && cfg.tts_mode === "mentions_subs") {
    if (!isMessageMentionOrPriority(msg, cfg.streamer_name)) {
      return;
    }
  }

  const body = sanitizeTextForTts(msg.text, cfg.tts_max_chars || 120);
  if (!body) return;

  // Prevent TTS lag backlog during rapid chat bursts using generation isolation
  if (
    (window.speechSynthesis.speaking || window.speechSynthesis.pending) &&
    activeUtterances.size >= 2
  ) {
    ttsGeneration += 1;
    activeUtterances.clear();
    window.speechSynthesis.cancel();
  }

  const gen = ttsGeneration;
  const spoken = cfg.tts_read_author ? `${msg.author} says: ${body}` : body;
  const utter = new SpeechSynthesisUtterance(spoken);
  utter.volume = Math.max(0.05, Math.min(1.0, cfg.tts_volume ?? 0.55));
  utter.rate = Math.max(0.8, Math.min(1.8, cfg.tts_rate ?? 1.15));
  utter.pitch = 1.0;

  // Prefer natural English voice if available on Windows 11
  const voices = cachedVoices.length > 0 ? cachedVoices : window.speechSynthesis.getVoices();
  const preferred =
    voices.find((v) => /natural|aria|jenny|guy|zira|david/i.test(v.name) && v.lang.startsWith("en")) ||
    voices.find((v) => v.lang.startsWith("en"));
  if (preferred) {
    utter.voice = preferred;
  }

  activeUtterances.add(utter);
  const cleanup = () => {
    if (gen === ttsGeneration) {
      activeUtterances.delete(utter);
    }
  };
  utter.onend = cleanup;
  utter.onerror = cleanup;

  window.speechSynthesis.speak(utter);
}
