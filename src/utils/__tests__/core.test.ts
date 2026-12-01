import { describe, it, expect, vi, afterEach } from "vitest";
import {
  extractTwitchChannelSlug,
  parseTwitchIrcLine,
  isChatMessageBlocked,
  getWebSandboxRuntime,
} from "../webRuntime";
import {
  isDirectMentionOrSuperChat,
  isMessageMentionOrPriority,
  ensureReadableAuthorColor,
} from "../chatAudio";
import { preloadGlobalEmotes, renderTextWithEmotes } from "../emotes";
import {
  SandboxBotEngine,
  evaluateBotTemplate,
  validateBackupBundleJson,
} from "../botEngine";
import type { ChatConfig, ChatMessage, MicDspSettings, RouterState, UpdateCheckResult } from "../../types";

function makeMsg(overrides: Partial<ChatMessage> = {}): ChatMessage {
  return {
    id: "m1",
    platform: "twitch",
    author: "ViewerOne",
    color: "#ffffff",
    text: "hello chat",
    badges: [],
    timestamp: "2026-01-01T00:00:00.000Z",
    ...overrides,
  };
}

function makeChatCfg(overrides: Partial<ChatConfig> = {}): ChatConfig {
  return {
    twitch_channel: "demo",
    yt_horizontal_url: "",
    yt_vertical_url: "",
    kick_channel: "",
    kick_chatroom_id: "",
    streamer_name: "Hrithik",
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
    filter_hide_commands: true,
    filter_block_links: true,
    filter_block_caps: true,
    filter_blocked_words: "badword, spamphrase",
    filter_blocked_users: "trolluser",
    ...overrides,
  };
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("Twitch IRC & moderation utilities", () => {
  it("extracts channel slugs from URLs, handles, and raw names", () => {
    expect(extractTwitchChannelSlug("https://www.twitch.tv/Shroud/")).toBe("shroud");
    expect(extractTwitchChannelSlug("#Tarik")).toBe("tarik");
    expect(extractTwitchChannelSlug("  streamer_kit_99  ")).toBe("streamer_kit_99");
    expect(extractTwitchChannelSlug("")).toBe("");
  });

  it("parses IRC PRIVMSG tags, badges, color, and text cleanly", () => {
    const line =
      "@badge-info=;badges=broadcaster/1,subscriber/12;color=#FF4500;display-name=AcePlayer;id=abc-123 :aceplayer!aceplayer@aceplayer.tmi.twitch.tv PRIVMSG #demo :GGs everyone!";
    const parsed = parseTwitchIrcLine(line);
    expect(parsed).not.toBeNull();
    expect(parsed?.author).toBe("AcePlayer");
    expect(parsed?.color).toBe("#FF4500");
    expect(parsed?.text).toBe("GGs everyone!");
    expect(parsed?.badges).toEqual(["broadcaster", "subscriber"]);
    expect(parsed?.id).toBe("abc-123");
    expect(parseTwitchIrcLine("PING :tmi.twitch.tv")).toBeNull();
  });

  it("enforces bot, command, link, caps, blocked word, and blocked user filters", () => {
    const cfg = makeChatCfg({
      filter_blocked_users: "@TrollUser\nSecondTroll, third_troll",
      filter_blocked_words: "badword\nspamphrase, forbidden",
    });
    expect(isChatMessageBlocked(makeMsg({ author: "Nightbot" }), cfg)).toBe(true);
    expect(isChatMessageBlocked(makeMsg({ text: "!uptime" }), cfg)).toBe(true);
    expect(isChatMessageBlocked(makeMsg({ text: "visit https://evil.example" }), cfg)).toBe(true);
    expect(isChatMessageBlocked(makeMsg({ text: "THIS IS ALL CAPS SPAM" }), cfg)).toBe(true);
    expect(isChatMessageBlocked(makeMsg({ text: "contains badword here" }), cfg)).toBe(true);
    expect(isChatMessageBlocked(makeMsg({ text: "contains spamphrase here" }), cfg)).toBe(true);
    expect(isChatMessageBlocked(makeMsg({ author: "TrollUser" }), cfg)).toBe(true);
    expect(isChatMessageBlocked(makeMsg({ author: "secondtroll" }), cfg)).toBe(true);
    expect(isChatMessageBlocked(makeMsg({ text: "Nice clutch!" }), cfg)).toBe(false);
  });
});

describe("chatAudio mention & color helpers", () => {
  it("detects direct mentions and superchats accurately", () => {
    expect(isDirectMentionOrSuperChat(makeMsg({ text: "hey @Hrithik nice shot" }), "Hrithik")).toBe(true);
    expect(isDirectMentionOrSuperChat(makeMsg({ text: "hey @hrithik_fan" }), "Hrithik")).toBe(false);
    expect(isDirectMentionOrSuperChat(makeMsg({ badges: ["superchat"] }), "Hrithik")).toBe(true);
    expect(isMessageMentionOrPriority(makeMsg({ badges: ["moderator"] }), "Hrithik")).toBe(true);
    expect(isMessageMentionOrPriority(makeMsg({ badges: ["subscriber"] }), "Hrithik")).toBe(false);
  });

  it("brightens dark author colors and falls back on invalid hex", () => {
    expect(ensureReadableAuthorColor("not-a-color")).toBe("#a5b4fc");
    expect(ensureReadableAuthorColor("#ffffff")).toBe("#ffffff");
    const brightened = ensureReadableAuthorColor("#000080");
    expect(brightened.startsWith("rgb(")).toBe(true);
  });
});

describe("WebSandboxRuntime IPC hardening", () => {
  it("honors persist=false without crashing and updates live mic/router state", async () => {
    const rt = getWebSandboxRuntime();
    const profile = await rt.invoke<{ settings: MicDspSettings }>("get_mic_profile");
    const updatedMic = await rt.invoke<MicDspSettings>("update_mic_settings", {
      settings: { ...profile.settings, input_gain_db: 3.5 },
      persist: false,
    });
    expect(updatedMic.input_gain_db).toBe(3.5);

    const router = await rt.invoke<RouterState>("refresh_audio_router");
    const strip0 = router.strips[0];
    const updatedRouter = await rt.invoke<RouterState>("update_router_strip", {
      strip: { ...strip0, monitor_volume: 0.72 },
      persist: false,
    });
    expect(updatedRouter.strips[0].monitor_volume).toBeCloseTo(0.72, 4);

    const updatedMaster = await rt.invoke<RouterState>("update_router_master", {
      monitorMasterVolume: 0.85,
      streamMasterVolume: 0.9,
      monitorMasterMuted: false,
      streamPrivacyShield: false,
      previewStreamInHeadphones: false,
      autoDuckEnabled: true,
      persist: false,
    });
    expect(updatedMaster.monitor_master_volume).toBeCloseTo(0.85, 4);
  });

  it("parses valid GitHub asset SHA-256 digests and ignores malformed ones", async () => {
    const validHash = "a".repeat(64);
    const mockFetch = vi.fn().mockResolvedValue({
      ok: true,
      json: async () => [
        {
          tag_name: "v0.1.0-build.12",
          name: "Streamer Kit v0.1.0 (Build 12)",
          published_at: "2026-12-01T00:00:00Z",
          body: "Release notes",
          draft: false,
          assets: [
            {
              name: "StreamerKit-Setup-0.1.0.exe",
              browser_download_url:
                "https://github.com/HrithikkShinde/streamer-kit-plus/releases/download/v0.1.0-build.12/StreamerKit-Setup-0.1.0.exe",
              size: 25_000_000,
              digest: `sha256:${validHash.toUpperCase()}`,
            },
          ],
        },
        {
          tag_name: "v0.1.0-build.11",
          published_at: "2026-11-30T00:00:00Z",
          draft: false,
          assets: [
            {
              name: "StreamerKit-Setup-0.1.0.exe",
              browser_download_url:
                "https://github.com/HrithikkShinde/streamer-kit-plus/releases/download/v0.1.0-build.11/StreamerKit-Setup-0.1.0.exe",
              size: 24_000_000,
              digest: "sha256:not-a-valid-hash",
            },
          ],
        },
      ],
    });
    vi.stubGlobal("fetch", mockFetch);

    const rt = getWebSandboxRuntime();
    const res = await rt.invoke<UpdateCheckResult>("check_for_updates");
    expect(res.releases).toHaveLength(2);
    expect(res.releases[0].asset_sha256).toBe(validHash);
    expect(res.releases[1].asset_sha256).toBeNull();
  });
});

describe("Emote preload validation", () => {
  it("loads valid emote IDs and rejects unsafe IDs", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation((url: string) => {
        if (url.includes("7tv.io")) {
          return Promise.resolve({
            ok: true,
            json: async () => ({
              emotes: [
                { name: "KEKW", id: "60ae958e229664e8667aea38" },
                { name: "BAD", id: "../../evil?x=1" },
              ],
            }),
          });
        }
        return Promise.resolve({ ok: true, json: async () => [] });
      })
    );

    await preloadGlobalEmotes();
    const renderedSafe = renderTextWithEmotes("lol KEKW gg");
    expect(Array.isArray(renderedSafe)).toBe(true);
    expect(renderTextWithEmotes("lol BAD gg")).toBe("lol BAD gg");
  });
});

function makeNowPlaying(overrides: Partial<{ title: string; artist: string; is_playing: boolean }> = {}) {
  return {
    title: overrides.title ?? "Nothing Playing",
    artist: overrides.artist ?? "",
    album: "",
    source_app: "Spotify.exe",
    platform: "spotify",
    is_playing: overrides.is_playing ?? false,
    position_secs: 0,
    duration_secs: 180,
    thumbnail_data_url: null,
  };
}

describe("Unified Bot Engine, Loyalty & Backup validation", () => {
  it("evaluates template variables and increments counters safely", () => {
    const out = evaluateBotTemplate(
      "Hey $(user)! Playing $(nowplaying) | Count: $(count +1) | Arg: $(1) | Rest: $(query)",
      {
        user: "AceViewer",
        args: ["Valorant", "Ranked", "Grind"],
        platform: "twitch",
        nowPlaying: makeNowPlaying({
          title: "Harder Better Faster Stronger",
          artist: "Daft Punk",
          is_playing: true,
        }),
        uptimeSecs: 4320,
        viewerPoints: 120,
        currencyName: "Coins",
        cmdList: "!uptime, !song",
        counter: 7,
      }
    );
    expect(out.counter).toBe(8);
    expect(out.rendered).toBe(
      "Hey AceViewer! Playing Harder Better Faster Stronger - Daft Punk | Count: 8 | Arg: Valorant | Rest: Valorant Ranked Grind"
    );
  });

  it("enforces moderator permissions on !addcom / !delcom and executes custom commands", () => {
    const engine = new SandboxBotEngine();
    const song = makeNowPlaying({ title: "Midnight City", artist: "M83", is_playing: true });

    const viewerTry = engine.handleChatMessage(
      makeMsg({ author: "RegularViewer", text: "!addcom !specs RTX 4080 + Ryzen 9", badges: [] }),
      song,
      "Hrithik"
    );
    expect(viewerTry.config_changed).toBe(false);
    expect(viewerTry.reply?.toLowerCase()).toContain("moderator");

    const modAdd = engine.handleChatMessage(
      makeMsg({ author: "ModHelper", text: "!addcom !specs RTX 4080 + Ryzen 9", badges: ["moderator"] }),
      song,
      "Hrithik"
    );
    expect(modAdd.matched).toBe(true);
    expect(modAdd.config_changed).toBe(true);
    expect(modAdd.reply).toContain("!specs");

    const runCmd = engine.handleChatMessage(
      makeMsg({ author: "RegularViewer", text: "!specs", badges: [] }),
      song,
      "Hrithik"
    );
    expect(runCmd.matched).toBe(true);
    expect(runCmd.reply).toBe("RTX 4080 + Ryzen 9");

    const modDel = engine.handleChatMessage(
      makeMsg({ author: "ModHelper", text: "!delcom !specs", badges: ["moderator"] }),
      song,
      "Hrithik"
    );
    expect(modDel.matched).toBe(true);
    expect(modDel.config_changed).toBe(true);
  });

  it("handles loyalty wallet points, insufficient balance checks, and !redeem actions", () => {
    const engine = new SandboxBotEngine();
    const song = makeNowPlaying();

    // Viewer starts with 0 points, chatting grants passive loyalty points (5 default)
    engine.handleChatMessage(makeMsg({ author: "LoyalFan", text: "first message!" }), song, "Hrithik");
    const balCheck = engine.handleChatMessage(
      makeMsg({ author: "LoyalFan", text: "!points" }),
      song,
      "Hrithik"
    );
    expect(balCheck.reply).toContain("5");

    // Trying to redeem a 500-point mute reward fails cleanly
    const tooPoor = engine.handleChatMessage(
      makeMsg({ author: "LoyalFan", text: "!redeem mute" }),
      song,
      "Hrithik"
    );
    expect(tooPoor.matched).toBe(true);
    expect(tooPoor.action).toBeUndefined();
    expect(tooPoor.reply).toContain("need");

    // Grant points and redeem successfully
    engine.adjustPoints("LoyalFan", 1000, "twitch");
    const redeemed = engine.handleChatMessage(
      makeMsg({ author: "LoyalFan", text: "!redeem mute" }),
      song,
      "Hrithik"
    );
    expect(redeemed.matched).toBe(true);
    expect(redeemed.action?.action_type).toBe("mute_mic");
    expect(redeemed.redemption_entry?.status).toBe("fulfilled");
  });

  it("validates FullBackupBundle JSON and rejects malformed or unsupported versions", () => {
    expect(() => validateBackupBundleJson("not json")).toThrow();
    expect(() => validateBackupBundleJson(JSON.stringify({ schema_version: 99 }))).toThrow();
    expect(() => validateBackupBundleJson(JSON.stringify({ schema_version: 1 }))).toThrow();

    const valid = validateBackupBundleJson(
      JSON.stringify({
        schema_version: 1,
        exported_at: "2026-12-01T00:00:00.000Z",
        app_version: "0.1.0",
        app_settings: { close_to_tray: true },
        mic_profile: { settings: {} },
        router_config: { strips: [] },
        chat_config: { twitch_channel: "demo" },
        media_config: { filter_mode: "all" },
        bot_config: { enabled: true, commands: [], timers: [], rewards: [] },
        loyalty_balances: {},
      })
    );
    expect(valid.schema_version).toBe(1);
    expect(valid.app_version).toBe("0.1.0");
  });

  it("triggers skip_song and sound_alert rewards and blocks paused rewards from redemption", () => {
    const engine = new SandboxBotEngine();
    const song = makeNowPlaying({ title: "Midnight City", artist: "M83", is_playing: true });

    const skipTest = engine.triggerRewardTest("rew-skip-song", "DJViewer", "", song);
    expect(skipTest.matched).toBe(true);
    expect(skipTest.action?.action_type).toBe("skip_song");

    const firstTest = engine.triggerRewardTest("rew-first", "EarlyBird", "", song);
    expect(firstTest.matched).toBe(true);
    expect(firstTest.action?.action_type).toBe("sound_alert");
    expect(firstTest.action?.target).toBe("fanfare");

    // Pausing a reward prevents redemption until resumed
    engine.adjustPoints("EarlyBird", 5000, "twitch");
    engine.updateConfig({
      ...engine.config,
      rewards: engine.config.rewards.map((r) =>
        r.id === "rew-first" ? { ...r, is_paused: true } : r
      ),
    });
    const pausedTry = engine.handleChatMessage(
      makeMsg({ author: "EarlyBird", text: "!redeem first" }),
      song,
      "Hrithik"
    );
    expect(pausedTry.action).toBeUndefined();
    expect(pausedTry.reply?.toLowerCase()).toContain("unknown reward");
  });

  it("imports Twitch Channel Points rewards without duplicating existing tiles and normalizes timer targets", () => {
    const engine = new SandboxBotEngine();
    const initialCount = engine.config.rewards.length;

    const touched = engine.importTwitchRewards([
      {
        id: "tw-100",
        title: "Skip Current Song",
        cost: 750,
        prompt: "Updated cost from Twitch",
        is_enabled: true,
        is_paused: false,
        is_user_input_required: false,
        global_cooldown_seconds: 90,
        max_per_stream: 5,
        max_per_user_per_stream: 2,
        background_color: "#5C0A34",
      },
      {
        id: "tw-200",
        title: "Pick My Hero",
        cost: 5000,
        prompt: "Choose my next agent!",
        is_enabled: true,
        is_paused: false,
        is_user_input_required: true,
        global_cooldown_seconds: 300,
        max_per_stream: 2,
        max_per_user_per_stream: 1,
        background_color: "#EC4899",
      },
    ]);

    expect(touched).toBe(2);
    expect(engine.config.rewards.length).toBe(initialCount + 1);
    const updatedSkip = engine.config.rewards.find((r) => r.twitch_reward_id === "tw-100");
    expect(updatedSkip?.cost).toBe(750);
    expect(updatedSkip?.max_per_stream).toBe(5);
    expect(updatedSkip?.action_type).toBe("skip_song");

    const importedHero = engine.config.rewards.find((r) => r.twitch_reward_id === "tw-200");
    expect(importedHero?.title).toBe("Pick My Hero");
    expect(importedHero?.require_input).toBe(true);

    // Timer target_platforms filters invalid entries and defaults safely
    const normalized = engine.updateConfig({
      ...engine.config,
      timers: [
        {
          id: "t-iso",
          name: "YT Only",
          message: "Subscribe on YouTube!",
          interval_mins: 20,
          min_chat_lines: 5,
          enabled: true,
          target_platforms: ["yt-h", "yt-v", "invalid-platform"],
        },
        {
          id: "t-empty",
          name: "Fallback Twitch",
          message: "Follow on Twitch!",
          interval_mins: 15,
          min_chat_lines: 3,
          enabled: true,
          target_platforms: [],
        },
      ],
    });
    expect(normalized.timers[0].target_platforms).toEqual(["yt-h", "yt-v"]);
    expect(normalized.timers[1].target_platforms).toEqual(["twitch"]);
  });

  it("supports YouTube single-account connect, broadcast updates, and Twitch reward import in WebSandboxRuntime", async () => {
    const rt = getWebSandboxRuntime();
    const ytStatus = await rt.invoke<{ connected: boolean; quota_used_today: number }>(
      "youtube_connect_oauth",
      { clientId: "1234567890-demo.apps.googleusercontent.com" }
    );
    expect(ytStatus.connected).toBe(true);

    const bcasts = await rt.invoke<{ id: string; title: string }[]>("youtube_list_broadcasts");
    expect(bcasts.length).toBeGreaterThanOrEqual(2);

    await rt.invoke("youtube_update_broadcast", {
      broadcastId: bcasts[0].id,
      title: "Updated Ranked Stream Title",
      description: "Testing live update",
    });
    const afterBcasts = await rt.invoke<{ id: string; title: string }[]>("youtube_list_broadcasts");
    expect(afterBcasts[0].title).toBe("Updated Ranked Stream Title");

    const importedSnap = await rt.invoke<{ config: { rewards: { title: string }[] } }>(
      "twitch_import_rewards"
    );
    expect(importedSnap.config.rewards.some((r) => r.title === "Pick My Hero")).toBe(true);

    const disconnected = await rt.invoke<{ connected: boolean }>("youtube_disconnect");
    expect(disconnected.connected).toBe(false);
  });
});


