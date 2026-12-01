import type {
  BotActionRequest,
  BotCommand,
  BotConfig,
  BotProcessResult,
  BotReward,
  BotSnapshot,
  BotTimer,
  ChatMessage,
  NowPlayingInfo,
  RedemptionLogEntry,
  TwitchAuthStatus,
  TwitchCustomReward,
  ViewerBalance,
  YouTubeAuthStatus,
} from "../types";

export const DEFAULT_YOUTUBE_STATUS: YouTubeAuthStatus = {
  connected: false,
  client_id: "",
  channel_id: "",
  channel_title: "",
  quota_used_today: 0,
  quota_daily_limit: 10000,
  last_error: null,
};

export function createDefaultBotConfig(): BotConfig {
  return {
    enabled: true,
    auto_reply_twitch: true,
    auto_reply_youtube: true,
    allow_mod_chat_crud: true,
    obs_ws_port: 4455,
    auto_backup_folder: "",
    loyalty: {
      enabled: true,
      currency_name: "Coins",
      points_per_message: 5,
      message_cooldown_secs: 30,
      sub_multiplier: 2.0,
    },
    commands: [
      {
        id: "cmd-discord",
        trigger: "!discord",
        aliases: ["!dc"],
        response: "Join our community Discord server! (Edit this link in Bot -> Commands)",
        permission: "everyone",
        cooldown_global_secs: 5,
        cooldown_user_secs: 15,
        enabled: true,
        counter: 0,
        uses: 0,
      },
      {
        id: "cmd-song",
        trigger: "!song",
        aliases: ["!np", "!music"],
        response: "Now playing: $(nowplaying)",
        permission: "everyone",
        cooldown_global_secs: 5,
        cooldown_user_secs: 10,
        enabled: true,
        counter: 0,
        uses: 0,
      },
      {
        id: "cmd-uptime",
        trigger: "!uptime",
        aliases: [],
        response: "Stream session has been active for $(uptime).",
        permission: "everyone",
        cooldown_global_secs: 5,
        cooldown_user_secs: 15,
        enabled: true,
        counter: 0,
        uses: 0,
      },
      {
        id: "cmd-lurk",
        trigger: "!lurk",
        aliases: [],
        response: "Thanks for lurking, $(user)! Appreciate you hanging out in the stream.",
        permission: "everyone",
        cooldown_global_secs: 3,
        cooldown_user_secs: 30,
        enabled: true,
        counter: 0,
        uses: 0,
      },
      {
        id: "cmd-deaths",
        trigger: "!deaths",
        aliases: ["!death"],
        response: "Death counter is now $(count +1)!",
        permission: "mod",
        cooldown_global_secs: 3,
        cooldown_user_secs: 5,
        enabled: true,
        counter: 0,
        uses: 0,
      },
      {
        id: "cmd-roll",
        trigger: "!roll",
        aliases: ["!dice"],
        response: "$(user) rolled a $(random 1 100)!",
        permission: "everyone",
        cooldown_global_secs: 3,
        cooldown_user_secs: 10,
        enabled: true,
        counter: 0,
        uses: 0,
      },
      {
        id: "cmd-8ball",
        trigger: "!8ball",
        aliases: [],
        response:
          "$(user), the magic 8-ball says: $(pick Definitely yes!|Ask again later.|No chance!|Outlook looks great!|100% locked in!)",
        permission: "everyone",
        cooldown_global_secs: 3,
        cooldown_user_secs: 10,
        enabled: true,
        counter: 0,
        uses: 0,
      },
      {
        id: "cmd-so",
        trigger: "!so",
        aliases: ["!shoutout"],
        response: "Go check out $(touser) and drop them a follow! https://twitch.tv/$(touser)",
        permission: "mod",
        cooldown_global_secs: 3,
        cooldown_user_secs: 5,
        enabled: true,
        counter: 0,
        uses: 0,
      },
      {
        id: "cmd-commands",
        trigger: "!commands",
        aliases: ["!help"],
        response: "Commands: $(cmdlist) | Points: !points, !top, !redeem <key>",
        permission: "everyone",
        cooldown_global_secs: 10,
        cooldown_user_secs: 20,
        enabled: true,
        counter: 0,
        uses: 0,
      },
    ],
    timers: [
      {
        id: "timer-socials",
        name: "Community & Discord Reminder",
        message:
          "Enjoying the stream? Type !discord to join the community or !commands to see bot commands & !redeem rewards!",
        interval_mins: 15,
        min_chat_lines: 6,
        enabled: false,
        target_platforms: ["twitch"],
      },
      {
        id: "timer-hydrate",
        name: "Hydrate & Stretch",
        message:
          "Quick reminder to grab some water and check your posture! You can also redeem !redeem hydrate with your $(currency).",
        interval_mins: 30,
        min_chat_lines: 10,
        enabled: false,
        target_platforms: ["twitch"],
      },
    ],
    rewards: [
      {
        id: "rew-skip-song",
        title: "Skip Current Song",
        redeem_key: "skip",
        cost: 500,
        prompt: "Skips the currently playing Spotify or YouTube Music track!",
        enabled: true,
        is_paused: false,
        require_input: false,
        cooldown_secs: 60,
        max_per_stream: 0,
        max_per_user_per_stream: 0,
        background_color: "#5C0A34",
        action_type: "skip_song",
        action_duration_secs: 0,
        action_target: "",
        chat_reply: "$(user) skipped the current track!",
        twitch_reward_id: null,
      },
      {
        id: "rew-mute",
        title: "Mute Mic (10s)",
        redeem_key: "mute",
        cost: 1000,
        prompt: "Mutes the streamer's microphone for 10 seconds!",
        enabled: true,
        is_paused: false,
        require_input: false,
        cooldown_secs: 120,
        max_per_stream: 0,
        max_per_user_per_stream: 0,
        background_color: "#EA337F",
        action_type: "mute_mic",
        action_duration_secs: 10,
        action_target: "",
        chat_reply: "$(user) redeemed Mute Mic! Mic is muted for 10 seconds.",
        twitch_reward_id: null,
      },
      {
        id: "rew-tts",
        title: "TTS Shoutout",
        redeem_key: "tts",
        cost: 500,
        prompt: "Read your custom message out loud on stream via TTS!",
        enabled: true,
        is_paused: false,
        require_input: true,
        cooldown_secs: 30,
        max_per_stream: 0,
        max_per_user_per_stream: 0,
        background_color: "#00897B",
        action_type: "tts_alert",
        action_duration_secs: 0,
        action_target: "$(user) says: $(query)",
        chat_reply: "TTS queued for $(user)!",
        twitch_reward_id: null,
      },
      {
        id: "rew-first",
        title: "1st !",
        redeem_key: "first",
        cost: 300,
        prompt: "Claim 1st place in chat today with a victory fanfare!",
        enabled: true,
        is_paused: false,
        require_input: false,
        cooldown_secs: 0,
        max_per_stream: 1,
        max_per_user_per_stream: 1,
        background_color: "#772CE8",
        action_type: "sound_alert",
        action_duration_secs: 0,
        action_target: "fanfare",
        chat_reply: "$(user) claimed 1st place in today's stream!",
        twitch_reward_id: null,
      },
      {
        id: "rew-hydrate",
        title: "Hydrate Check",
        redeem_key: "hydrate",
        cost: 300,
        prompt: "Remind the streamer to drink water!",
        enabled: true,
        is_paused: false,
        require_input: false,
        cooldown_secs: 60,
        max_per_stream: 0,
        max_per_user_per_stream: 0,
        background_color: "#0284C7",
        action_type: "sound_alert",
        action_duration_secs: 0,
        action_target: "chime",
        chat_reply: "$(user) called a Hydrate Check! Drink up!",
        twitch_reward_id: null,
      },
      {
        id: "rew-obs-scene",
        title: "OBS Facecam Zoom (15s)",
        redeem_key: "scene",
        cost: 1500,
        prompt: "Switches OBS to your chosen scene for 15 seconds then auto-reverts!",
        enabled: false,
        is_paused: false,
        require_input: false,
        cooldown_secs: 180,
        max_per_stream: 0,
        max_per_user_per_stream: 0,
        background_color: "#F97316",
        action_type: "obs_scene",
        action_duration_secs: 15,
        action_target: "Facecam",
        chat_reply: "$(user) switched OBS to Facecam for 15 seconds!",
        twitch_reward_id: null,
      },
    ],
  };
}

export function normalizeTrigger(raw: string): string {
  const t = raw.trim().toLowerCase();
  if (!t) return "";
  return t.startsWith("!") ? t : `!${t}`;
}

function permissionRank(role: string): number {
  switch (role.trim().toLowerCase()) {
    case "broadcaster":
    case "owner":
    case "streamer":
      return 4;
    case "mod":
    case "moderator":
      return 3;
    case "vip":
      return 2;
    case "sub":
    case "subscriber":
    case "member":
    case "founder":
      return 1;
    default:
      return 0;
  }
}

function userPermissionRank(msg: ChatMessage, streamerName: string): number {
  let best = 0;
  if (streamerName.trim() && msg.author.trim().toLowerCase() === streamerName.trim().toLowerCase()) {
    best = 4;
  }
  for (const badge of msg.badges) {
    const b = badge.trim().toLowerCase();
    const r =
      b.includes("broadcaster") || b.includes("owner")
        ? 4
        : b.includes("mod")
        ? 3
        : b.includes("vip")
        ? 2
        : b.includes("sub") || b.includes("founder") || b.includes("member")
        ? 1
        : 0;
    if (r > best) best = r;
  }
  return best;
}

function formatUptime(secs: number): string {
  const hrs = Math.floor(secs / 3600);
  const mins = Math.floor((secs % 3600) / 60);
  const rem = Math.floor(secs % 60);
  if (hrs > 0) return `${hrs}h ${mins}m`;
  if (mins > 0) return `${mins}m ${rem}s`;
  return `${rem}s`;
}

export interface TemplateContext {
  user: string;
  args: string[];
  platform: string;
  nowPlaying: NowPlayingInfo;
  uptimeSecs: number;
  viewerPoints: number;
  currencyName: string;
  cmdList: string;
  counter: number;
}

export function evaluateBotTemplate(
  template: string,
  ctx: TemplateContext
): { rendered: string; counter: number } {
  let counter = ctx.counter;
  const query = ctx.args.join(" ");
  const touser = (ctx.args[0] || "").replace(/^@/, "").trim() || ctx.user;
  const npTitle = ctx.nowPlaying.title?.trim() || "";
  const nowPlayingStr =
    !npTitle || npTitle.toLowerCase() === "nothing playing"
      ? "Nothing playing right now"
      : ctx.nowPlaying.artist?.trim()
      ? `${npTitle} - ${ctx.nowPlaying.artist.trim()}`
      : npTitle;

  const rendered = template.replace(/\$\(([^)]+)\)/g, (_full, rawExpr: string) => {
    const expr = rawExpr.trim();
    const lower = expr.toLowerCase();
    if (lower === "user" || lower === "sender") return ctx.user;
    if (lower === "touser" || lower === "target") return touser;
    if (lower === "query" || lower === "args") return query;
    if (lower === "1") return ctx.args[0] ?? "";
    if (lower === "2") return ctx.args[1] ?? "";
    if (lower === "3") return ctx.args[2] ?? "";
    if (lower === "song" || lower === "track") return npTitle;
    if (lower === "artist") return ctx.nowPlaying.artist || "";
    if (lower === "nowplaying" || lower === "np") return nowPlayingStr;
    if (lower === "platform") return ctx.platform;
    if (lower === "uptime") return formatUptime(ctx.uptimeSecs);
    if (lower === "points" || lower === "balance") return String(ctx.viewerPoints);
    if (lower === "currency") return ctx.currencyName;
    if (lower === "cmdlist") return ctx.cmdList;
    if (lower === "count") return String(counter);
    if (lower.startsWith("count ")) {
      const op = expr.slice(6).trim();
      if (op.toLowerCase() === "reset") {
        counter = 0;
      } else {
        const delta = Number.parseInt(op, 10);
        if (!Number.isNaN(delta)) counter += delta;
      }
      return String(counter);
    }
    if (lower.startsWith("random ")) {
      const nums = expr
        .slice(7)
        .trim()
        .split(/\s+/)
        .map((n) => Number.parseInt(n, 10))
        .filter((n) => !Number.isNaN(n));
      const lo = nums.length >= 2 ? Math.min(nums[0], nums[1]) : 1;
      const hi = nums.length >= 2 ? Math.max(nums[0], nums[1]) : Math.max(1, nums[0] ?? 100);
      return String(Math.floor(Math.random() * (hi - lo + 1)) + lo);
    }
    if (lower.startsWith("pick ")) {
      const choices = expr
        .slice(5)
        .split("|")
        .map((s) => s.trim())
        .filter(Boolean);
      if (choices.length === 0) return "";
      return choices[Math.floor(Math.random() * choices.length)];
    }
    return `$(${expr})`;
  });

  return { rendered, counter };
}

export class SandboxBotEngine {
  config: BotConfig;
  loyalty: Record<string, ViewerBalance>;
  redemptions: RedemptionLogEntry[] = [];
  private startedAtMs = Date.now();
  private cmdGlobalCd = new Map<string, number>();
  private cmdUserCd = new Map<string, number>();
  private rewardCd = new Map<string, number>();
  private loyaltyMsgCd = new Map<string, number>();

  constructor(initialConfig?: Partial<BotConfig>, initialLoyalty?: Record<string, ViewerBalance>) {
    const def = createDefaultBotConfig();
    this.config = {
      ...def,
      ...initialConfig,
      loyalty: { ...def.loyalty, ...(initialConfig?.loyalty ?? {}) },
      commands: initialConfig?.commands ?? def.commands,
      timers: initialConfig?.timers ?? def.timers,
      rewards: initialConfig?.rewards ?? def.rewards,
    };
    this.loyalty = initialLoyalty ? { ...initialLoyalty } : {};
  }

  private enabledCmdList(): string {
    const list = this.config.commands.filter((c) => c.enabled).map((c) => c.trigger);
    return list.length ? list.join(", ") : "None";
  }

  updateConfig(next: BotConfig): BotConfig {
    const normalizedCommands: BotCommand[] = next.commands
      .map((c) => {
        const trigger = normalizeTrigger(c.trigger);
        return {
          ...c,
          trigger,
          aliases: (c.aliases || [])
            .map(normalizeTrigger)
            .filter((a) => Boolean(a) && a !== trigger),
          cooldown_global_secs: Math.max(0, Math.min(3600, Number(c.cooldown_global_secs) || 0)),
          cooldown_user_secs: Math.max(0, Math.min(3600, Number(c.cooldown_user_secs) || 0)),
        };
      })
      .filter((c) => Boolean(c.trigger));

    const normalizedTimers: BotTimer[] = next.timers.map((t) => {
      const validTargets = (t.target_platforms || []).filter((p) =>
        p === "twitch" || p === "yt-h" || p === "yt-v"
      );
      return {
        ...t,
        interval_mins: Math.max(1, Math.min(240, Number(t.interval_mins) || 15)),
        min_chat_lines: Math.max(0, Math.min(500, Number(t.min_chat_lines) || 0)),
        target_platforms: validTargets.length > 0 ? validTargets : ["twitch"],
      };
    });

    const normalizedRewards: BotReward[] = next.rewards.map((r) => ({
      ...r,
      redeem_key: r.redeem_key.trim().toLowerCase().replace(/^!+/, ""),
      cost: Math.max(1, Number(r.cost) || 1),
      is_paused: Boolean(r.is_paused),
      cooldown_secs: Math.max(0, Math.min(86400, Number(r.cooldown_secs) || 0)),
      max_per_stream: Math.max(0, Math.min(10000, Number(r.max_per_stream) || 0)),
      max_per_user_per_stream: Math.max(0, Math.min(1000, Number(r.max_per_user_per_stream) || 0)),
      action_duration_secs: Math.max(0, Math.min(300, Number(r.action_duration_secs) || 0)),
    }));

    this.config = {
      ...next,
      auto_reply_youtube: next.auto_reply_youtube ?? true,
      obs_ws_port: next.obs_ws_port || 4455,
      commands: normalizedCommands,
      timers: normalizedTimers,
      rewards: normalizedRewards,
      loyalty: {
        ...next.loyalty,
        currency_name: next.loyalty.currency_name?.trim() || "Coins",
        points_per_message: Math.max(1, Math.min(10000, Number(next.loyalty.points_per_message) || 5)),
        message_cooldown_secs: Math.max(5, Math.min(600, Number(next.loyalty.message_cooldown_secs) || 30)),
        sub_multiplier: Math.max(1, Math.min(10, Number(next.loyalty.sub_multiplier) || 2)),
      },
    };
    return this.config;
  }

  importTwitchRewards(remoteRewards: TwitchCustomReward[]): number {
    let touched = 0;
    const nextRewards = [...this.config.rewards];

    for (const remote of remoteRewards) {
      const idx = nextRewards.findIndex(
        (r) =>
          r.twitch_reward_id === remote.id ||
          r.title.trim().toLowerCase() === remote.title.trim().toLowerCase()
      );
      if (idx !== -1) {
        const cur = nextRewards[idx];
        nextRewards[idx] = {
          ...cur,
          title: remote.title,
          cost: Math.max(1, remote.cost),
          prompt: remote.prompt,
          enabled: remote.is_enabled,
          is_paused: remote.is_paused,
          require_input: remote.is_user_input_required,
          cooldown_secs: remote.global_cooldown_seconds ?? cur.cooldown_secs,
          max_per_stream: remote.max_per_stream ?? cur.max_per_stream ?? 0,
          max_per_user_per_stream:
            remote.max_per_user_per_stream ?? cur.max_per_user_per_stream ?? 0,
          background_color: remote.background_color || cur.background_color,
          twitch_reward_id: remote.id,
        };
        touched += 1;
      } else {
        const baseKey =
          remote.title
            .toLowerCase()
            .replace(/[^a-z0-9]+/g, "")
            .slice(0, 14) || "reward";
        let redeemKey = baseKey;
        let suffix = 2;
        while (nextRewards.some((r) => r.redeem_key.toLowerCase() === redeemKey)) {
          redeemKey = `${baseKey}${suffix}`;
          suffix += 1;
        }
        nextRewards.push({
          id: `rew-tw-${remote.id}`,
          title: remote.title,
          redeem_key: redeemKey,
          cost: Math.max(1, remote.cost),
          prompt: remote.prompt,
          enabled: remote.is_enabled,
          is_paused: remote.is_paused,
          require_input: remote.is_user_input_required,
          cooldown_secs: remote.global_cooldown_seconds ?? 0,
          max_per_stream: remote.max_per_stream ?? 0,
          max_per_user_per_stream: remote.max_per_user_per_stream ?? 0,
          background_color: remote.background_color || "#772CE8",
          action_type: "none",
          action_duration_secs: 0,
          action_target: "",
          chat_reply: `$(user) redeemed ${remote.title}!`,
          twitch_reward_id: remote.id,
        });
        touched += 1;
      }
    }

    this.config = { ...this.config, rewards: nextRewards };
    return touched;
  }

  getSnapshot(
    twitchStatus: TwitchAuthStatus,
    youtubeStatus: YouTubeAuthStatus = DEFAULT_YOUTUBE_STATUS
  ): BotSnapshot {
    const all = Object.values(this.loyalty).sort(
      (a, b) => b.points - a.points || a.username.localeCompare(b.username)
    );
    return {
      config: structuredClone(this.config),
      top_viewers: all.slice(0, 25),
      total_viewers: all.length,
      recent_redemptions: [...this.redemptions],
      twitch_status: twitchStatus,
      youtube_status: youtubeStatus,
    };
  }

  adjustPoints(username: string, delta: number, platform = "twitch"): ViewerBalance {
    const key = username.trim().toLowerCase();
    if (!key) throw new Error("Username cannot be empty.");
    const nowIso = new Date().toISOString();
    const existing = this.loyalty[key] ?? {
      username: key,
      display_name: username.trim(),
      platform,
      points: 0,
      messages: 0,
      last_seen_iso: nowIso,
    };
    const next: ViewerBalance = {
      ...existing,
      points: Math.max(0, existing.points + delta),
      last_seen_iso: nowIso,
    };
    this.loyalty[key] = next;
    return next;
  }

  resetCounters(): BotConfig {
    this.config = {
      ...this.config,
      commands: this.config.commands.map((c) => ({ ...c, counter: 0, uses: 0 })),
    };
    return this.config;
  }

  handleChatMessage(
    msg: ChatMessage,
    nowPlaying: NowPlayingInfo,
    streamerName: string
  ): BotProcessResult {
    if (!this.config.enabled) {
      return { matched: false, config_changed: false };
    }
    const nowMs = Date.now();
    const rank = userPermissionRank(msg, streamerName);
    const key = msg.author.trim().toLowerCase();
    let viewerPoints = this.loyalty[key]?.points ?? 0;

    if (key) {
      const lastEarn = this.loyaltyMsgCd.get(key) ?? 0;
      const canEarn =
        this.config.loyalty.enabled &&
        nowMs - lastEarn >= this.config.loyalty.message_cooldown_secs * 1000;
      const earned = canEarn
        ? Math.max(
            1,
            Math.round(
              this.config.loyalty.points_per_message *
                (rank >= 1 ? this.config.loyalty.sub_multiplier : 1)
            )
          )
        : 0;
      if (canEarn) this.loyaltyMsgCd.set(key, nowMs);
      const prev = this.loyalty[key] ?? {
        username: key,
        display_name: msg.author.trim(),
        platform: msg.platform,
        points: 0,
        messages: 0,
        last_seen_iso: new Date().toISOString(),
      };
      const updated: ViewerBalance = {
        ...prev,
        display_name: msg.author.trim(),
        platform: msg.platform,
        messages: prev.messages + 1,
        points: prev.points + earned,
        last_seen_iso: new Date().toISOString(),
      };
      this.loyalty[key] = updated;
      viewerPoints = updated.points;
    }

    const trimmed = msg.text.trim();
    if (!trimmed.startsWith("!")) {
      return { matched: false, config_changed: false };
    }
    const parts = trimmed.split(/\s+/);
    const rawCmd = parts[0].toLowerCase();
    const args = parts.slice(1);

    if (
      this.config.allow_mod_chat_crud &&
      (rawCmd === "!addcom" || rawCmd === "!editcom" || rawCmd === "!delcom")
    ) {
      if (rank < 3) {
        return {
          matched: true,
          reply: `@${msg.author}, only Moderators or the Broadcaster can manage commands.`,
          config_changed: false,
        };
      }
      return this.handleChatCrud(rawCmd, args, msg.author);
    }

    const currencyCmd = `!${this.config.loyalty.currency_name.toLowerCase()}`;
    if (rawCmd === "!points" || rawCmd === "!balance" || rawCmd === currencyCmd) {
      const target = args[0]?.replace(/^@/, "").trim();
      const who = target || msg.author;
      const pts = target ? this.loyalty[target.toLowerCase()]?.points ?? 0 : viewerPoints;
      return {
        matched: true,
        reply: `${who} has ${pts} ${this.config.loyalty.currency_name}.`,
        config_changed: false,
      };
    }

    if (rawCmd === "!top" || rawCmd === "!leaderboard") {
      const top5 = Object.values(this.loyalty)
        .sort((a, b) => b.points - a.points)
        .slice(0, 5)
        .map((v, i) => `${i + 1}. ${v.display_name} (${v.points})`);
      return {
        matched: true,
        reply: top5.length
          ? `Top ${this.config.loyalty.currency_name} Leaderboard: ${top5.join(" | ")}`
          : `No ${this.config.loyalty.currency_name} earned yet — chat to start earning!`,
        config_changed: false,
      };
    }

    if (rawCmd === "!redeem") {
      return this.handleRedeem(msg, args, nowPlaying);
    }

    const cmdIdx = this.config.commands.findIndex(
      (c) =>
        c.enabled &&
        (c.trigger.toLowerCase() === rawCmd ||
          c.aliases.some((al) => al.toLowerCase() === rawCmd))
    );
    if (cmdIdx === -1) {
      return { matched: false, config_changed: false };
    }

    const cmd = this.config.commands[cmdIdx];
    if (rank < permissionRank(cmd.permission)) {
      return { matched: true, config_changed: false };
    }
    if (rank < 4) {
      const lastG = this.cmdGlobalCd.get(cmd.id) ?? 0;
      if (nowMs - lastG < cmd.cooldown_global_secs * 1000) {
        return { matched: true, config_changed: false };
      }
      const ukey = `${cmd.id}:${key}`;
      const lastU = this.cmdUserCd.get(ukey) ?? 0;
      if (nowMs - lastU < cmd.cooldown_user_secs * 1000) {
        return { matched: true, config_changed: false };
      }
      this.cmdGlobalCd.set(cmd.id, nowMs);
      this.cmdUserCd.set(ukey, nowMs);
    }

    const evalRes = evaluateBotTemplate(cmd.response, {
      user: msg.author,
      args,
      platform: msg.platform,
      nowPlaying,
      uptimeSecs: Math.floor((Date.now() - this.startedAtMs) / 1000),
      viewerPoints,
      currencyName: this.config.loyalty.currency_name,
      cmdList: this.enabledCmdList(),
      counter: cmd.counter,
    });

    const counterChanged = evalRes.counter !== cmd.counter;
    this.config.commands[cmdIdx] = {
      ...cmd,
      uses: cmd.uses + 1,
      counter: evalRes.counter,
    };

    return {
      matched: true,
      reply: evalRes.rendered,
      config_changed: counterChanged,
    };
  }

  private handleChatCrud(cmd: string, args: string[], author: string): BotProcessResult {
    if (cmd === "!delcom") {
      const trig = normalizeTrigger(args[0] || "");
      if (!trig) {
        return { matched: true, reply: "Usage: !delcom <!trigger>", config_changed: false };
      }
      const before = this.config.commands.length;
      this.config.commands = this.config.commands.filter(
        (c) => c.trigger.toLowerCase() !== trig.toLowerCase()
      );
      if (this.config.commands.length < before) {
        return {
          matched: true,
          reply: `@${author}, removed command ${trig}.`,
          config_changed: true,
        };
      }
      return {
        matched: true,
        reply: `@${author}, command ${trig} was not found.`,
        config_changed: false,
      };
    }

    if (args.length < 2) {
      return {
        matched: true,
        reply: `Usage: ${cmd} <!trigger> <response text>`,
        config_changed: false,
      };
    }
    const trig = normalizeTrigger(args[0]);
    const response = args.slice(1).join(" ");
    const idx = this.config.commands.findIndex(
      (c) => c.trigger.toLowerCase() === trig.toLowerCase()
    );
    if (idx !== -1) {
      if (cmd === "!addcom") {
        return {
          matched: true,
          reply: `@${author}, ${trig} already exists. Use !editcom ${trig} <new response>.`,
          config_changed: false,
        };
      }
      this.config.commands[idx] = { ...this.config.commands[idx], response };
      return { matched: true, reply: `@${author}, updated command ${trig}!`, config_changed: true };
    }
    if (cmd === "!editcom") {
      return {
        matched: true,
        reply: `@${author}, ${trig} does not exist yet. Use !addcom ${trig} <response>.`,
        config_changed: false,
      };
    }
    this.config.commands.push({
      id: `cmd-${Date.now()}`,
      trigger: trig,
      aliases: [],
      response,
      permission: "everyone",
      cooldown_global_secs: 5,
      cooldown_user_secs: 15,
      enabled: true,
      counter: 0,
      uses: 0,
    });
    return { matched: true, reply: `@${author}, added command ${trig}!`, config_changed: true };
  }

  private handleRedeem(
    msg: ChatMessage,
    args: string[],
    nowPlaying: NowPlayingInfo
  ): BotProcessResult {
    if (args.length === 0) {
      const list = this.config.rewards
        .filter((r) => r.enabled && !r.is_paused)
        .map((r) => `${r.redeem_key} (${r.cost} ${this.config.loyalty.currency_name})`);
      return {
        matched: true,
        reply: list.length
          ? `Available !redeem rewards: ${list.join(" | ")}`
          : "No rewards are currently active.",
        config_changed: false,
      };
    }
    const reqKey = args[0].toLowerCase();
    const reward = this.config.rewards.find(
      (r) => r.enabled && !r.is_paused && r.redeem_key.toLowerCase() === reqKey
    );
    if (!reward) {
      return {
        matched: true,
        reply: `@${msg.author}, unknown reward '${args[0]}'. Type !redeem to see available rewards.`,
        config_changed: false,
      };
    }
    const userInput = args.slice(1).join(" ");
    if (reward.require_input && !userInput.trim()) {
      return {
        matched: true,
        reply: `@${msg.author}, please include a message: !redeem ${reward.redeem_key} <your message>`,
        config_changed: false,
      };
    }
    const nowMs = Date.now();
    const lastCd = this.rewardCd.get(reward.id) ?? 0;
    const elapsedSecs = Math.floor((nowMs - lastCd) / 1000);
    if (elapsedSecs < reward.cooldown_secs) {
      return {
        matched: true,
        reply: `@${msg.author}, '${reward.title}' is on cooldown (${reward.cooldown_secs - elapsedSecs}s left).`,
        config_changed: false,
      };
    }

    const userKey = msg.author.trim().toLowerCase();
    const bal = this.loyalty[userKey];
    const have = bal?.points ?? 0;
    if (have < reward.cost) {
      return {
        matched: true,
        reply: `@${msg.author}, you need ${reward.cost} ${this.config.loyalty.currency_name} for '${reward.title}' (you have ${have}).`,
        config_changed: false,
      };
    }
    this.rewardCd.set(reward.id, nowMs);
    this.loyalty[userKey] = { ...bal, points: have - reward.cost };
    return this.buildRewardResult(reward, msg.author, msg.platform, "loyalty", userInput, have - reward.cost, nowPlaying);
  }

  triggerRewardTest(
    rewardId: string,
    user: string,
    input: string,
    nowPlaying: NowPlayingInfo
  ): BotProcessResult {
    const reward = this.config.rewards.find((r) => r.id === rewardId);
    if (!reward) throw new Error("Reward not found.");
    return this.buildRewardResult(
      reward,
      user.trim() || "TestViewer",
      "twitch",
      "test",
      input,
      1000,
      nowPlaying
    );
  }

  private buildRewardResult(
    reward: BotReward,
    user: string,
    platform: string,
    source: string,
    userInput: string,
    viewerPoints: number,
    nowPlaying: NowPlayingInfo
  ): BotProcessResult {
    const args = userInput.trim() ? userInput.trim().split(/\s+/) : [];
    const ctx: TemplateContext = {
      user,
      args,
      platform,
      nowPlaying,
      uptimeSecs: Math.floor((Date.now() - this.startedAtMs) / 1000),
      viewerPoints,
      currencyName: this.config.loyalty.currency_name,
      cmdList: this.enabledCmdList(),
      counter: 0,
    };
    const reply = evaluateBotTemplate(
      reward.chat_reply?.trim() || `$(user) redeemed ${reward.title}!`,
      ctx
    ).rendered;

    let action: BotActionRequest | null = null;
    if (reward.action_type && reward.action_type !== "none") {
      const ttsText =
        reward.action_type === "tts_alert"
          ? evaluateBotTemplate(reward.action_target || "$(user) redeemed $(query)", ctx).rendered
          : "";
      action = {
        action_type: reward.action_type,
        duration_secs: reward.action_duration_secs,
        target: reward.action_target,
        tts_text: ttsText,
        user,
        reward_title: reward.title,
      };
    }

    const entry: RedemptionLogEntry = {
      id: `red-${Date.now()}-${Math.floor(Math.random() * 1000)}`,
      reward_title: reward.title,
      user,
      platform,
      source,
      cost: reward.cost,
      user_input: userInput,
      status: "fulfilled",
      detail: action ? `Triggered ${action.action_type}` : "Chat reply sent",
      timestamp: new Date().toISOString(),
    };
    this.redemptions = [entry, ...this.redemptions].slice(0, 100);
    return {
      matched: true,
      reply,
      action,
      redemption_entry: entry,
      config_changed: false,
    };
  }
}

export function validateBackupBundleJson(raw: string): Record<string, unknown> {
  if (raw.length > 8 * 1024 * 1024) {
    throw new Error("Backup file exceeds the 8 MB safety limit.");
  }
  const parsed: unknown = JSON.parse(raw);
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    throw new Error("Backup file must be a valid Streamer Kit JSON object.");
  }
  const obj = parsed as Record<string, unknown>;
  const ver = Number(obj.schema_version);
  if (!Number.isInteger(ver) || ver < 1 || ver > 5) {
    throw new Error("Unsupported or missing Streamer Kit backup schema_version.");
  }
  if (!obj.bot_config || !obj.app_settings) {
    throw new Error("Backup file is missing required Streamer Kit configuration sections.");
  }
  return obj;
}
