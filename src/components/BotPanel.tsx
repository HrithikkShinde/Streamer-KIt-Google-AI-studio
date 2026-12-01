import { useEffect, useRef, useState } from "react";
import {
  isInteractiveRuntime,
  safeInvoke as invoke,
  safeListen as listen,
} from "../utils/tauriBridge";
import {
  Bot,
  Gift,
  Clock,
  Tv,
  Plus,
  Trash2,
  Play,
  Send,
  RefreshCw,
  CheckCircle2,
  AlertCircle,
  Sparkles,
  ExternalLink,
  Search,
  Coins,
  Link2,
  Unlink,
  RotateCcw,
  Lock,
  Download,
  Pause,
  SkipForward,
  Volume2,
  MicOff,
  Youtube,
  ChevronDown,
  ChevronUp,
  Sliders,
} from "lucide-react";
import type {
  BotCommand,
  BotConfig,
  BotProcessResult,
  BotReward,
  BotSnapshot,
  BotTimer,
  TwitchAuthStatus,
  TwitchCategoryOption,
  TwitchChannelInfo,
  TwitchDeviceAuthStart,
  YouTubeAuthStatus,
  YouTubeBroadcastInfo,
} from "../types";
import { DEFAULT_YOUTUBE_STATUS } from "../utils/botEngine";

type SubTab = "commands" | "rewards" | "timers" | "accounts";

let botSnapshotCache: BotSnapshot | null = null;

const TWITCH_TILE_COLORS: { hex: string; label: string }[] = [
  { hex: "#00897B", label: "Teal" },
  { hex: "#5C0A34", label: "Burgundy" },
  { hex: "#F97316", label: "Orange" },
  { hex: "#EC4899", label: "Hot Pink" },
  { hex: "#772CE8", label: "Twitch Purple" },
  { hex: "#0284C7", label: "Sky Blue" },
  { hex: "#16A34A", label: "Emerald" },
  { hex: "#EA337F", label: "Magenta" },
  { hex: "#DC2626", label: "Crimson" },
  { hex: "#6B21A8", label: "Deep Violet" },
];

const TIMER_PLATFORMS: { id: "twitch" | "yt-h" | "yt-v"; label: string; activeClass: string }[] = [
  {
    id: "twitch",
    label: "Twitch",
    activeClass: "bg-purple-500/20 border-purple-400/50 text-purple-200",
  },
  {
    id: "yt-h",
    label: "YT Horizontal",
    activeClass: "bg-red-500/20 border-red-400/50 text-red-200",
  },
  {
    id: "yt-v",
    label: "YT Shorts",
    activeClass: "bg-amber-500/20 border-amber-400/50 text-amber-200",
  },
];

const REWARD_TEMPLATES: Omit<BotReward, "id">[] = [
  {
    title: "Skip Current Song",
    redeem_key: "skip",
    cost: 500,
    prompt: "Skips the currently playing Spotify or YouTube Music song!",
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
    title: "Mute Mic (10s)",
    redeem_key: "mute",
    cost: 1000,
    prompt: "Mutes your microphone for 10 seconds then auto-unmutes!",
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
    title: "TTS Shoutout",
    redeem_key: "tts",
    cost: 500,
    prompt: "Speak your custom message on stream via TTS!",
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
    title: "Pick My Hero",
    redeem_key: "hero",
    cost: 5000,
    prompt: "Tell me which hero, agent, or loadout to play next match!",
    enabled: true,
    is_paused: false,
    require_input: true,
    cooldown_secs: 300,
    max_per_stream: 3,
    max_per_user_per_stream: 1,
    background_color: "#EC4899",
    action_type: "tts_alert",
    action_duration_secs: 0,
    action_target: "$(user) picked your next hero: $(query)",
    chat_reply: "$(user) chose the next hero: $(query)!",
    twitch_reward_id: null,
  },
  {
    title: "Hype Sound Alert",
    redeem_key: "hype",
    cost: 300,
    prompt: "Play a hype synth alert sound in the streamer's headphones!",
    enabled: true,
    is_paused: false,
    require_input: false,
    cooldown_secs: 45,
    max_per_stream: 0,
    max_per_user_per_stream: 0,
    background_color: "#F97316",
    action_type: "sound_alert",
    action_duration_secs: 0,
    action_target: "hype",
    chat_reply: "$(user) triggered a Hype Alert!",
    twitch_reward_id: null,
  },
  {
    title: "OBS Scene Switch (15s)",
    redeem_key: "scene",
    cost: 1500,
    prompt: "Switches OBS scene for 15 seconds then auto-reverts!",
    enabled: true,
    is_paused: false,
    require_input: false,
    cooldown_secs: 180,
    max_per_stream: 0,
    max_per_user_per_stream: 0,
    background_color: "#0284C7",
    action_type: "obs_scene",
    action_duration_secs: 15,
    action_target: "Facecam",
    chat_reply: "$(user) switched OBS to Facecam for 15 seconds!",
    twitch_reward_id: null,
  },
];

function getRewardActionBadge(actionType: string): { label: string; icon: typeof Gift } {
  switch (actionType) {
    case "skip_song":
      return { label: "Skip Song", icon: SkipForward };
    case "mute_mic":
      return { label: "Mute Mic", icon: MicOff };
    case "tts_alert":
      return { label: "TTS Voice", icon: Volume2 };
    case "sound_alert":
      return { label: "Sound FX", icon: Sparkles };
    case "obs_scene":
      return { label: "OBS Scene", icon: Tv };
    default:
      return { label: "Chat Reply", icon: Gift };
  }
}

export default function BotPanel() {
  const [subTab, setSubTab] = useState<SubTab>("rewards");
  const [snapshot, setSnapshot] = useState<BotSnapshot | null>(() => botSnapshotCache);
  const [banner, setBanner] = useState<{ ok: boolean; msg: string } | null>(null);
  const [saving, setSaving] = useState(false);

  // Selected Twitch Channel Point tile in Rewards Studio
  const [selectedRewardId, setSelectedRewardId] = useState<string | null>(null);
  const [showLoyaltyDrawer, setShowLoyaltyDrawer] = useState(false);
  const [importingTwitch, setImportingTwitch] = useState(false);
  const [syncingRewardId, setSyncingRewardId] = useState<string | null>(null);

  // Simulator state
  const [simUser, setSimUser] = useState("AlexFPS");
  const [simRole, setSimRole] = useState("mod");
  const [simPlatform, setSimPlatform] = useState("twitch");
  const [simText, setSimText] = useState("!song");
  const [simResult, setSimResult] = useState<{ platform: string; text: string } | null>(null);

  // New Command form
  const [newCmdTrigger, setNewCmdTrigger] = useState("");
  const [newCmdAliases, setNewCmdAliases] = useState("");
  const [newCmdResponse, setNewCmdResponse] = useState("");
  const [newCmdPerm, setNewCmdPerm] = useState("everyone");
  const [newCmdGlobalCd, setNewCmdGlobalCd] = useState(5);
  const [newCmdUserCd, setNewCmdUserCd] = useState(15);

  // New Timer form
  const [newTimerName, setNewTimerName] = useState("");
  const [newTimerMsg, setNewTimerMsg] = useState("");
  const [newTimerInterval, setNewTimerInterval] = useState(15);
  const [newTimerMinLines, setNewTimerMinLines] = useState(6);
  const [newTimerPlatforms, setNewTimerPlatforms] = useState<string[]>(["twitch"]);

  // Points grant form
  const [grantUser, setGrantUser] = useState("");
  const [grantDelta, setGrantDelta] = useState(250);

  // Twitch Device Auth & Stream Control
  const [clientIdInput, setClientIdInput] = useState("");
  const [deviceAuth, setDeviceAuth] = useState<TwitchDeviceAuthStart | null>(null);
  const [authBusy, setAuthBusy] = useState(false);
  const pollTimerRef = useRef<number | null>(null);

  const [channelInfo, setChannelInfo] = useState<TwitchChannelInfo | null>(null);
  const [streamTitleInput, setStreamTitleInput] = useState("");
  const [catQuery, setCatQuery] = useState("");
  const [catResults, setCatResults] = useState<TwitchCategoryOption[]>([]);
  const [selectedCat, setSelectedCat] = useState<{ id: string; name: string } | null>(null);
  const [streamBusy, setStreamBusy] = useState(false);

  // YouTube Single-Account PKCE OAuth & Live Broadcast Control
  const [ytClientIdInput, setYtClientIdInput] = useState("");
  const [ytClientSecretInput, setYtClientSecretInput] = useState("");
  const [ytAuthBusy, setYtAuthBusy] = useState(false);
  const [ytBroadcasts, setYtBroadcasts] = useState<YouTubeBroadcastInfo[]>([]);
  const [selectedYtBroadcastId, setSelectedYtBroadcastId] = useState("");
  const [ytTitleInput, setYtTitleInput] = useState("");
  const [ytDescInput, setYtDescInput] = useState("");
  const [ytBusy, setYtBusy] = useState(false);

  const [obsPasswordInput, setObsPasswordInput] = useState("");

  const canRun = isInteractiveRuntime();

  const loadSnapshot = async () => {
    try {
      const snap = await invoke<BotSnapshot>("get_bot_snapshot");
      botSnapshotCache = snap;
      setSnapshot(snap);
      if (snap.twitch_status.client_id && !clientIdInput) {
        setClientIdInput(snap.twitch_status.client_id);
      }
      if (snap.youtube_status?.client_id && !ytClientIdInput) {
        setYtClientIdInput(snap.youtube_status.client_id);
      }
      setSelectedRewardId((cur) => {
        if (cur && snap.config.rewards.some((r) => r.id === cur)) return cur;
        return snap.config.rewards[0]?.id ?? null;
      });
    } catch (e) {
      setBanner({ ok: false, msg: `Failed to load Bot settings: ${String(e)}` });
    }
  };

  useEffect(() => {
    if (!canRun) return;
    let cancelled = false;
    void loadSnapshot();
    const unlisten = listen("bot-updated", () => {
      if (!cancelled) {
        invoke<BotSnapshot>("get_bot_snapshot")
          .then((snap) => {
            if (!cancelled) {
              botSnapshotCache = snap;
              setSnapshot(snap);
            }
          })
          .catch(() => {});
      }
    });
    return () => {
      cancelled = true;
      if (pollTimerRef.current !== null) {
        clearInterval(pollTimerRef.current);
        pollTimerRef.current = null;
      }
      unlisten.then((fn) => fn()).catch(() => {});
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [canRun]);

  useEffect(() => {
    if (!snapshot?.twitch_status.connected) return;
    invoke<TwitchChannelInfo>("twitch_get_channel_info")
      .then((info) => {
        setChannelInfo(info);
        setStreamTitleInput(info.title);
        if (info.game_id) {
          setSelectedCat({ id: info.game_id, name: info.game_name });
        }
      })
      .catch(() => {});
  }, [snapshot?.twitch_status.connected]);

  const loadYouTubeBroadcasts = async () => {
    try {
      const list = await invoke<YouTubeBroadcastInfo[]>("youtube_list_broadcasts");
      setYtBroadcasts(list);
      if (list.length > 0) {
        const pick = list.find((b) => b.id === selectedYtBroadcastId) ?? list[0];
        setSelectedYtBroadcastId(pick.id);
        setYtTitleInput(pick.title);
        setYtDescInput(pick.description);
      }
    } catch (e) {
      setBanner({ ok: false, msg: `Could not load YouTube broadcasts: ${String(e)}` });
    }
  };

  useEffect(() => {
    if (!snapshot?.youtube_status?.connected) {
      setYtBroadcasts([]);
      setSelectedYtBroadcastId("");
      return;
    }
    void loadYouTubeBroadcasts();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [snapshot?.youtube_status?.connected]);

  const saveConfig = async (nextConfig: BotConfig, successMsg?: string) => {
    setSaving(true);
    try {
      const snap = await invoke<BotSnapshot>("update_bot_config", { config: nextConfig });
      botSnapshotCache = snap;
      setSnapshot(snap);
      if (successMsg) setBanner({ ok: true, msg: successMsg });
    } catch (e) {
      setBanner({ ok: false, msg: String(e) });
    } finally {
      setSaving(false);
    }
  };

  const updateRewardLocal = (rewardId: string, patch: Partial<BotReward>) => {
    setSnapshot((prev) =>
      prev
        ? {
            ...prev,
            config: {
              ...prev.config,
              rewards: prev.config.rewards.map((r) =>
                r.id === rewardId ? { ...r, ...patch } : r
              ),
            },
          }
        : prev
    );
  };

  const updateRewardAndSave = async (
    rewardId: string,
    patch: Partial<BotReward>,
    successMsg?: string
  ) => {
    if (!snapshot) return;
    const nextRewards = snapshot.config.rewards.map((r) =>
      r.id === rewardId ? { ...r, ...patch } : r
    );
    await saveConfig({ ...snapshot.config, rewards: nextRewards }, successMsg);
  };

  const handleSimulateChat = async () => {
    if (!simText.trim()) return;
    try {
      const res = await invoke<BotProcessResult>("simulate_bot_chat", {
        author: simUser.trim() || "TestViewer",
        text: simText.trim(),
        role: simRole,
        platform: simPlatform,
      });
      if (res.reply) {
        setSimResult({ platform: simPlatform, text: res.reply });
      } else if (res.matched) {
        setSimResult({
          platform: simPlatform,
          text: "(Matched, suppressed by permission or cooldown)",
        });
      } else {
        setSimResult({
          platform: simPlatform,
          text: "(No command matched — loyalty points still awarded if enabled)",
        });
      }
      await loadSnapshot();
    } catch (e) {
      setSimResult({ platform: simPlatform, text: `Error: ${String(e)}` });
    }
  };

  const handleAddCommand = async () => {
    if (!snapshot || !newCmdTrigger.trim() || !newCmdResponse.trim()) return;
    const aliases = newCmdAliases
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    const created: BotCommand = {
      id: `cmd-${Date.now()}`,
      trigger: newCmdTrigger.trim(),
      aliases,
      response: newCmdResponse.trim(),
      permission: newCmdPerm,
      cooldown_global_secs: Number(newCmdGlobalCd) || 5,
      cooldown_user_secs: Number(newCmdUserCd) || 15,
      enabled: true,
      counter: 0,
      uses: 0,
    };
    await saveConfig(
      { ...snapshot.config, commands: [...snapshot.config.commands, created] },
      `Added command ${created.trigger.startsWith("!") ? created.trigger : `!${created.trigger}`}.`
    );
    setNewCmdTrigger("");
    setNewCmdAliases("");
    setNewCmdResponse("");
  };

  const handleAddTimer = async () => {
    if (!snapshot || !newTimerName.trim() || !newTimerMsg.trim()) return;
    const targets = newTimerPlatforms.length > 0 ? newTimerPlatforms : ["twitch"];
    const created: BotTimer = {
      id: `timer-${Date.now()}`,
      name: newTimerName.trim(),
      message: newTimerMsg.trim(),
      interval_mins: Math.max(1, Number(newTimerInterval) || 15),
      min_chat_lines: Math.max(0, Number(newTimerMinLines) || 6),
      enabled: true,
      target_platforms: targets,
    };
    await saveConfig(
      { ...snapshot.config, timers: [...snapshot.config.timers, created] },
      `Added smart timer "${created.name}".`
    );
    setNewTimerName("");
    setNewTimerMsg("");
  };

  const toggleTimerPlatform = (timer: BotTimer, platformId: string) => {
    if (!snapshot) return;
    const cur = timer.target_platforms?.length ? timer.target_platforms : ["twitch"];
    const has = cur.includes(platformId);
    const next = has ? cur.filter((p) => p !== platformId) : [...cur, platformId];
    if (next.length === 0) {
      setBanner({ ok: false, msg: "A timer must target at least one platform." });
      return;
    }
    void saveConfig({
      ...snapshot.config,
      timers: snapshot.config.timers.map((x) =>
        x.id === timer.id ? { ...x, target_platforms: next } : x
      ),
    });
  };

  const handleAddRewardTemplate = async (tpl: Omit<BotReward, "id">) => {
    if (!snapshot) return;
    const uniqueKey = snapshot.config.rewards.some((r) => r.redeem_key === tpl.redeem_key)
      ? `${tpl.redeem_key}${snapshot.config.rewards.length + 1}`
      : tpl.redeem_key;
    const created: BotReward = {
      ...tpl,
      id: `rew-${Date.now()}`,
      redeem_key: uniqueKey,
    };
    await saveConfig(
      { ...snapshot.config, rewards: [...snapshot.config.rewards, created] },
      `Added reward tile "${created.title}" (${created.cost.toLocaleString()} pts).`
    );
    setSelectedRewardId(created.id);
  };

  const handleCreateBlankReward = async () => {
    if (!snapshot) return;
    const idx = snapshot.config.rewards.length + 1;
    const created: BotReward = {
      id: `rew-${Date.now()}`,
      title: `Custom Reward ${idx}`,
      redeem_key: `reward${idx}`,
      cost: 500,
      prompt: "Redeem this custom Twitch Channel Points reward!",
      enabled: true,
      is_paused: false,
      require_input: false,
      cooldown_secs: 30,
      max_per_stream: 0,
      max_per_user_per_stream: 0,
      background_color: TWITCH_TILE_COLORS[idx % TWITCH_TILE_COLORS.length].hex,
      action_type: "none",
      action_duration_secs: 0,
      action_target: "",
      chat_reply: `$(user) redeemed Custom Reward ${idx}!`,
      twitch_reward_id: null,
    };
    await saveConfig(
      { ...snapshot.config, rewards: [...snapshot.config.rewards, created] },
      `Created new Channel Points tile "${created.title}".`
    );
    setSelectedRewardId(created.id);
  };

  const handleImportTwitchRewards = async () => {
    setImportingTwitch(true);
    setBanner(null);
    try {
      const snap = await invoke<BotSnapshot>("twitch_import_rewards");
      botSnapshotCache = snap;
      setSnapshot(snap);
      setBanner({
        ok: true,
        msg: `Imported & synced your existing Twitch Channel Points tiles (${snap.config.rewards.length} total).`,
      });
    } catch (e) {
      setBanner({ ok: false, msg: String(e) });
    } finally {
      setImportingTwitch(false);
    }
  };

  const handleTestReward = async (reward: BotReward) => {
    try {
      const res = await invoke<BotProcessResult>("trigger_bot_reward_test", {
        rewardId: reward.id,
        testUser: "AlexFPS",
        testInput: "Let's gooo Streamer Kit!",
      });
      setBanner({
        ok: true,
        msg: res.reply || `Triggered test for "${reward.title}".`,
      });
      await loadSnapshot();
    } catch (e) {
      setBanner({ ok: false, msg: `Reward test failed: ${String(e)}` });
    }
  };

  const handleSyncRewardToTwitch = async (reward: BotReward) => {
    setSyncingRewardId(reward.id);
    setBanner(null);
    try {
      const synced = await invoke<{ id: string; title: string }>("twitch_sync_reward", {
        rewardId: reward.id,
      });
      setBanner({
        ok: true,
        msg: `Synced "${synced.title}" directly to your Twitch Channel Points drawer!`,
      });
      await loadSnapshot();
    } catch (e) {
      setBanner({ ok: false, msg: String(e) });
    } finally {
      setSyncingRewardId(null);
    }
  };

  const handleDeleteRewardFromTwitch = async (reward: BotReward) => {
    if (!reward.twitch_reward_id) return;
    setSyncingRewardId(reward.id);
    setBanner(null);
    try {
      await invoke("twitch_delete_reward", {
        rewardId: reward.id,
        twitchRewardId: reward.twitch_reward_id,
      });
      setBanner({
        ok: true,
        msg: `Removed "${reward.title}" from Twitch Channel Points (local tile preserved).`,
      });
      await loadSnapshot();
    } catch (e) {
      setBanner({ ok: false, msg: String(e) });
    } finally {
      setSyncingRewardId(null);
    }
  };

  const handleGrantPoints = async () => {
    if (!grantUser.trim()) return;
    try {
      const bal = await invoke<{ display_name: string; points: number }>("adjust_viewer_points", {
        username: grantUser.trim(),
        delta: Number(grantDelta) || 0,
        platform: "twitch",
      });
      setBanner({
        ok: true,
        msg: `${bal.display_name} now has ${bal.points} ${snapshot?.config.loyalty.currency_name ?? "Coins"}.`,
      });
      setGrantUser("");
      await loadSnapshot();
    } catch (e) {
      setBanner({ ok: false, msg: String(e) });
    }
  };

  const handleStartTwitchDeviceAuth = async () => {
    const cid = clientIdInput.trim();
    if (!cid) {
      setBanner({
        ok: false,
        msg: "Paste your free Twitch App Client ID (from dev.twitch.tv/console) first.",
      });
      return;
    }
    setAuthBusy(true);
    setBanner(null);
    try {
      const start = await invoke<TwitchDeviceAuthStart>("twitch_start_device_auth", {
        clientId: cid,
      });
      setDeviceAuth(start);
      invoke("open_external_link", { url: start.verification_uri }).catch(() => {});

      if (pollTimerRef.current !== null) clearInterval(pollTimerRef.current);
      const intervalMs = Math.max(2000, (start.interval || 5) * 1000);
      pollTimerRef.current = window.setInterval(async () => {
        try {
          const st = await invoke<TwitchAuthStatus | null>("twitch_poll_device_auth", {
            clientId: cid,
            deviceCode: start.device_code,
          });
          if (st && st.connected) {
            if (pollTimerRef.current !== null) {
              clearInterval(pollTimerRef.current);
              pollTimerRef.current = null;
            }
            setDeviceAuth(null);
            setBanner({
              ok: true,
              msg: `Connected to Twitch as ${st.display_name}! Channel Points, Stream Control & Twitch replies are live.`,
            });
            await loadSnapshot();
          }
        } catch (err) {
          if (pollTimerRef.current !== null) {
            clearInterval(pollTimerRef.current);
            pollTimerRef.current = null;
          }
          setDeviceAuth(null);
          setBanner({ ok: false, msg: String(err) });
        }
      }, intervalMs);
    } catch (e) {
      setBanner({ ok: false, msg: String(e) });
    } finally {
      setAuthBusy(false);
    }
  };

  const handleDisconnectTwitch = async () => {
    if (pollTimerRef.current !== null) {
      clearInterval(pollTimerRef.current);
      pollTimerRef.current = null;
    }
    setDeviceAuth(null);
    await invoke("twitch_disconnect").catch(() => {});
    setChannelInfo(null);
    setBanner({ ok: true, msg: "Disconnected Twitch account and cleared local encrypted token." });
    await loadSnapshot();
  };

  const handleConnectYouTube = async () => {
    const cid = ytClientIdInput.trim();
    if (!cid) {
      setBanner({
        ok: false,
        msg: "Paste your Google OAuth Desktop Client ID (from Google Cloud Console) first.",
      });
      return;
    }
    setYtAuthBusy(true);
    setBanner(null);
    try {
      const st = await invoke<YouTubeAuthStatus>("youtube_connect_oauth", {
        clientId: cid,
        clientSecret: ytClientSecretInput.trim() || null,
      });
      setYtClientSecretInput("");
      setBanner({
        ok: true,
        msg: `Connected to YouTube as ${st.channel_title}! Bot replies to YT Horizontal & YT Shorts are now strictly isolated.`,
      });
      await loadSnapshot();
    } catch (e) {
      setBanner({ ok: false, msg: String(e) });
    } finally {
      setYtAuthBusy(false);
    }
  };

  const handleDisconnectYouTube = async () => {
    await invoke("youtube_disconnect").catch(() => {});
    setYtBroadcasts([]);
    setSelectedYtBroadcastId("");
    setBanner({ ok: true, msg: "Disconnected YouTube account and cleared local encrypted token." });
    await loadSnapshot();
  };

  const handleUpdateYouTubeBroadcast = async () => {
    if (!selectedYtBroadcastId || !ytTitleInput.trim()) return;
    setYtBusy(true);
    setBanner(null);
    try {
      await invoke("youtube_update_broadcast", {
        broadcastId: selectedYtBroadcastId,
        title: ytTitleInput.trim(),
        description: ytDescInput,
      });
      setBanner({ ok: true, msg: "Updated YouTube Live Title & Description!" });
      await loadYouTubeBroadcasts();
      await loadSnapshot();
    } catch (e) {
      setBanner({ ok: false, msg: String(e) });
    } finally {
      setYtBusy(false);
    }
  };

  const handleSearchCategories = async () => {
    if (!catQuery.trim()) return;
    try {
      const list = await invoke<TwitchCategoryOption[]>("twitch_search_categories", {
        query: catQuery.trim(),
      });
      setCatResults(list);
    } catch (e) {
      setBanner({ ok: false, msg: String(e) });
    }
  };

  const handleUpdateStreamInfo = async () => {
    setStreamBusy(true);
    setBanner(null);
    try {
      await invoke("twitch_update_channel_info", {
        title: streamTitleInput.trim() || null,
        gameId: selectedCat?.id || null,
      });
      setBanner({
        ok: true,
        msg: "Updated Twitch Stream Title & Category directly from Streamer Kit!",
      });
      const info = await invoke<TwitchChannelInfo>("twitch_get_channel_info").catch(() => null);
      if (info) setChannelInfo(info);
    } catch (e) {
      setBanner({ ok: false, msg: String(e) });
    } finally {
      setStreamBusy(false);
    }
  };

  if (!snapshot) {
    return <div className="p-6 text-sm text-zinc-400">Loading Unified Bot &amp; Rewards...</div>;
  }

  const cfg = snapshot.config;
  const tw = snapshot.twitch_status;
  const yt = snapshot.youtube_status ?? DEFAULT_YOUTUBE_STATUS;
  const selectedReward =
    cfg.rewards.find((r) => r.id === selectedRewardId) ?? cfg.rewards[0] ?? null;
  const ytQuotaPct = Math.min(
    100,
    Math.round(((yt.quota_used_today || 0) / Math.max(1, yt.quota_daily_limit || 10000)) * 100)
  );

  return (
    <div className="space-y-4 text-zinc-100">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-3 bg-[#131720] border border-white/10 rounded-xl px-5 py-3.5">
        <div className="flex items-center gap-3">
          <div className="w-9 h-9 rounded-xl bg-indigo-500/20 border border-indigo-400/35 flex items-center justify-center">
            <Bot className="w-5 h-5 text-indigo-300" />
          </div>
          <div>
            <div className="text-sm font-bold flex items-center gap-2">
              <span>Unified Bot &amp; Channel Points Studio</span>
              <span
                className={`text-[10px] font-bold px-2 py-0.5 rounded border ${
                  cfg.enabled
                    ? "bg-emerald-500/15 border-emerald-500/35 text-emerald-300"
                    : "bg-zinc-700/40 border-white/10 text-zinc-400"
                }`}
              >
                {cfg.enabled ? "ENGINE LIVE" : "PAUSED"}
              </span>
            </div>
            <div className="text-[11px] text-zinc-400">
              Twitch Channel Points tiles, per-platform isolated replies (Twitch / YT Horizontal / YT Shorts) &amp; smart timers — 100% local.
            </div>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={saving}
            onClick={() => saveConfig({ ...cfg, enabled: !cfg.enabled })}
            className={`px-3 py-1.5 rounded-lg text-xs font-bold border transition ${
              cfg.enabled
                ? "bg-emerald-600/25 border-emerald-400/45 text-emerald-200 hover:bg-emerald-600/35"
                : "bg-surface-700 border-white/10 text-zinc-300 hover:bg-surface-600"
            }`}
          >
            {cfg.enabled ? "Bot Enabled" : "Bot Disabled"}
          </button>

          <button
            type="button"
            onClick={() => setSubTab("accounts")}
            className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-bold border transition ${
              tw.connected
                ? "bg-purple-500/20 border-purple-400/40 text-purple-200"
                : "bg-surface-700 border-white/10 text-zinc-300 hover:bg-surface-600"
            }`}
          >
            <Tv className="w-3.5 h-3.5" />
            {tw.connected ? `Twitch: ${tw.display_name}` : "Connect Twitch"}
          </button>

          <button
            type="button"
            onClick={() => setSubTab("accounts")}
            className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-bold border transition ${
              yt.connected
                ? "bg-red-500/20 border-red-400/40 text-red-200"
                : "bg-surface-700 border-white/10 text-zinc-300 hover:bg-surface-600"
            }`}
          >
            <Youtube className="w-3.5 h-3.5" />
            {yt.connected ? `YT: ${yt.channel_title}` : "Connect YouTube"}
          </button>
        </div>
      </div>

      {/* Sub-tab bar */}
      <div className="flex flex-wrap gap-2">
        {(
          [
            { id: "rewards", label: `Twitch Points & Rewards (${cfg.rewards.length})`, icon: Gift },
            { id: "commands", label: `Commands (${cfg.commands.length})`, icon: Bot },
            { id: "timers", label: `Smart Timers (${cfg.timers.length})`, icon: Clock },
            { id: "accounts", label: "Stream Control & Accounts", icon: Tv },
          ] as const
        ).map((tab) => {
          const Icon = tab.icon;
          const active = subTab === tab.id;
          return (
            <button
              key={tab.id}
              type="button"
              onClick={() => setSubTab(tab.id)}
              className={`inline-flex items-center gap-2 px-3.5 py-2 rounded-xl text-xs font-bold border transition ${
                active
                  ? "bg-indigo-600/25 border-indigo-400/45 text-white"
                  : "bg-[#131720] border-white/10 text-zinc-400 hover:text-zinc-200 hover:bg-surface-700/50"
              }`}
            >
              <Icon className="w-3.5 h-3.5" />
              {tab.label}
            </button>
          );
        })}
      </div>

      {banner && (
        <div
          className={`flex items-center justify-between gap-2 px-4 py-2.5 rounded-xl border text-xs ${
            banner.ok
              ? "bg-emerald-500/10 border-emerald-500/30 text-emerald-200"
              : "bg-rose-500/10 border-rose-500/35 text-rose-200"
          }`}
        >
          <div className="flex items-center gap-2">
            {banner.ok ? (
              <CheckCircle2 className="w-4 h-4 flex-shrink-0 text-emerald-400" />
            ) : (
              <AlertCircle className="w-4 h-4 flex-shrink-0 text-rose-400" />
            )}
            <span>{banner.msg}</span>
          </div>
          <button
            type="button"
            onClick={() => setBanner(null)}
            className="text-[11px] opacity-70 hover:opacity-100"
          >
            Dismiss
          </button>
        </div>
      )}

      {/* SUB-TAB 1: TWITCH CHANNEL POINTS & REWARDS STUDIO */}
      {subTab === "rewards" && (
        <div className="space-y-4">
          {/* Action Toolbar */}
          <div className="bg-[#131720] border border-purple-500/30 rounded-xl p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <div className="text-xs font-bold text-purple-200 flex items-center gap-2">
                  <Sparkles className="w-4 h-4 text-purple-400" />
                  Twitch Channel Points Drawer — Live Tile Studio
                </div>
                <p className="text-[11px] text-zinc-400 mt-0.5">
                  Build, customize, pause, or import your Twitch Channel Points tiles and wire them straight to{" "}
                  <strong className="text-zinc-200">Skip Current Song</strong>,{" "}
                  <strong className="text-zinc-200">Mute Mic</strong>,{" "}
                  <strong className="text-zinc-200">TTS</strong>,{" "}
                  <strong className="text-zinc-200">Sound FX</strong>, and{" "}
                  <strong className="text-zinc-200">OBS Scene Switch</strong>.
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  disabled={!tw.connected || importingTwitch}
                  onClick={handleImportTwitchRewards}
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-purple-600/25 hover:bg-purple-600/40 disabled:opacity-40 border border-purple-400/40 text-xs font-bold text-purple-100 transition"
                  title={
                    tw.connected
                      ? "Pull your existing Twitch Channel Points rewards into Streamer Kit"
                      : "Connect Twitch in Stream Control & Accounts first"
                  }
                >
                  <Download className={`w-3.5 h-3.5 ${importingTwitch ? "animate-bounce" : ""}`} />
                  {importingTwitch ? "Importing..." : "Import Existing Twitch Rewards"}
                </button>
                <button
                  type="button"
                  disabled={saving}
                  onClick={handleCreateBlankReward}
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-xs font-bold text-white transition"
                >
                  <Plus className="w-3.5 h-3.5" /> New Tile
                </button>
              </div>
            </div>

            {/* 1-Click Quick Templates */}
            <div className="flex flex-wrap items-center gap-1.5 pt-2 border-t border-white/[0.06]">
              <span className="text-[10px] font-bold uppercase tracking-wider text-zinc-500 mr-1">
                Quick Add:
              </span>
              {REWARD_TEMPLATES.map((tpl) => (
                <button
                  key={tpl.title}
                  type="button"
                  onClick={() => handleAddRewardTemplate(tpl)}
                  className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-white/[0.04] hover:bg-purple-600/25 border border-white/10 hover:border-purple-400/40 text-[11px] font-semibold text-zinc-200 transition"
                >
                  <span
                    className="w-2.5 h-2.5 rounded-sm flex-shrink-0"
                    style={{ backgroundColor: tpl.background_color }}
                  />
                  {tpl.title}
                  <span className="text-[10px] text-zinc-400 font-mono">
                    {tpl.cost.toLocaleString()}
                  </span>
                </button>
              ))}
            </div>
          </div>

          {/* Main Split: Twitch Tile Grid (Left) + Selected Tile Inspector (Right) */}
          <div className="grid grid-cols-1 xl:grid-cols-12 gap-4 items-start">
            {/* Twitch Power-ups & Rewards Style Grid */}
            <div className="xl:col-span-7 bg-[#11141c] border border-white/10 rounded-xl p-4 space-y-3">
              <div className="flex items-center justify-between">
                <div className="text-xs font-bold text-zinc-200">
                  Channel Points Grid Preview ({cfg.rewards.length} tiles)
                </div>
                <span className="text-[11px] text-zinc-500">
                  Click any tile to edit, test, or push to Twitch
                </span>
              </div>

              {cfg.rewards.length === 0 ? (
                <div className="p-8 text-center text-xs text-zinc-500 border border-dashed border-white/10 rounded-xl">
                  No reward tiles yet. Click <strong>New Tile</strong>, pick a{" "}
                  <strong>Quick Add</strong> preset above, or import your existing rewards from Twitch.
                </div>
              ) : (
                <div className="grid grid-cols-2 sm:grid-cols-3 gap-3">
                  {cfg.rewards.map((rew) => {
                    const isSelected = selectedReward?.id === rew.id;
                    const badge = getRewardActionBadge(rew.action_type);
                    const ActionIcon = badge.icon;
                    const dimmed = !rew.enabled || Boolean(rew.is_paused);
                    return (
                      <button
                        key={rew.id}
                        type="button"
                        onClick={() => setSelectedRewardId(rew.id)}
                        className={`group text-left rounded-xl p-2 transition border ${
                          isSelected
                            ? "bg-white/[0.06] border-purple-400 ring-2 ring-purple-500/30"
                            : "bg-transparent border-transparent hover:bg-white/[0.03] hover:border-white/10"
                        }`}
                      >
                        {/* Colored Twitch Square Tile */}
                        <div
                          className={`relative aspect-[5/4] w-full rounded-xl flex flex-col items-center justify-between p-2.5 shadow-inner transition ${
                            dimmed ? "opacity-45 grayscale-[35%]" : ""
                          }`}
                          style={{ backgroundColor: rew.background_color || "#772CE8" }}
                        >
                          <div className="w-full flex items-center justify-between gap-1">
                            {rew.twitch_reward_id ? (
                              <span className="px-1.5 py-0.5 rounded bg-black/55 text-[9px] font-extrabold uppercase tracking-wider text-emerald-300">
                                LIVE
                              </span>
                            ) : (
                              <span className="px-1.5 py-0.5 rounded bg-black/45 text-[9px] font-bold uppercase tracking-wider text-white/80">
                                LOCAL
                              </span>
                            )}
                            {rew.is_paused ? (
                              <span className="px-1.5 py-0.5 rounded bg-amber-500/90 text-[9px] font-extrabold uppercase text-black">
                                PAUSED
                              </span>
                            ) : !rew.enabled ? (
                              <span className="px-1.5 py-0.5 rounded bg-zinc-900/85 text-[9px] font-extrabold uppercase text-zinc-300">
                                OFF
                              </span>
                            ) : null}
                          </div>

                          {/* Center Icon Orb */}
                          <div className="w-10 h-10 rounded-full bg-black/25 border border-white/25 flex items-center justify-center shadow-md group-hover:scale-105 transition">
                            <ActionIcon className="w-5 h-5 text-white drop-shadow" />
                          </div>

                          {/* Twitch Cost Pill */}
                          <div className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-md bg-black/60 text-white text-[11px] font-extrabold font-mono">
                            <span className="w-2.5 h-2.5 rounded-full border-2 border-amber-300 inline-block" />
                            {rew.cost.toLocaleString()}
                          </div>
                        </div>

                        {/* Title & Action label beneath tile */}
                        <div className="mt-2 px-0.5">
                          <div className="text-xs font-bold text-zinc-100 truncate">
                            {rew.title}
                          </div>
                          <div className="text-[10px] text-zinc-400 flex items-center justify-between mt-0.5">
                            <span>{badge.label}</span>
                            <span className="font-mono text-zinc-500">!redeem {rew.redeem_key}</span>
                          </div>
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>

            {/* Selected Tile Inspector & Twitch Sync Controls */}
            <div className="xl:col-span-5 bg-[#131720] border border-white/10 rounded-xl p-4 space-y-3.5">
              {selectedReward ? (
                <>
                  <div className="flex items-start justify-between gap-2 pb-2.5 border-b border-white/[0.08]">
                    <div className="flex items-center gap-2.5 min-w-0">
                      <div
                        className="w-9 h-9 rounded-lg flex items-center justify-center flex-shrink-0 border border-white/20"
                        style={{ backgroundColor: selectedReward.background_color || "#772CE8" }}
                      >
                        <Sliders className="w-4 h-4 text-white" />
                      </div>
                      <div className="min-w-0">
                        <div className="text-xs font-bold text-white truncate">
                          {selectedReward.title}
                        </div>
                        <div className="text-[11px] text-zinc-400">
                          {selectedReward.twitch_reward_id
                            ? "Linked to your Twitch Channel Points"
                            : "Ready to push to Twitch Channel Points"}
                        </div>
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => handleTestReward(selectedReward)}
                      className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-[11px] font-bold text-white flex-shrink-0 transition"
                    >
                      <Play className="w-3 h-3" /> Test Live
                    </button>
                  </div>

                  {/* Color Swatches */}
                  <div className="space-y-1.5">
                    <span className="text-[11px] text-zinc-400">Tile Background Color</span>
                    <div className="flex flex-wrap gap-1.5">
                      {TWITCH_TILE_COLORS.map((sw) => {
                        const picked =
                          (selectedReward.background_color || "").toLowerCase() ===
                          sw.hex.toLowerCase();
                        return (
                          <button
                            key={sw.hex}
                            type="button"
                            title={sw.label}
                            onClick={() =>
                              updateRewardAndSave(selectedReward.id, {
                                background_color: sw.hex,
                              })
                            }
                            className={`w-6 h-6 rounded-md transition ${
                              picked
                                ? "ring-2 ring-white ring-offset-2 ring-offset-[#131720] scale-110"
                                : "opacity-80 hover:opacity-100"
                            }`}
                            style={{ backgroundColor: sw.hex }}
                          />
                        );
                      })}
                    </div>
                  </div>

                  {/* Title, Cost, Key */}
                  <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5 text-xs">
                    <label className="sm:col-span-2 space-y-1">
                      <span className="text-[11px] text-zinc-400">Reward Title (max 45 chars)</span>
                      <input
                        maxLength={45}
                        value={selectedReward.title}
                        onChange={(e) =>
                          updateRewardLocal(selectedReward.id, { title: e.target.value })
                        }
                        onBlur={() => saveConfig(cfg)}
                        className="w-full px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10"
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[11px] text-zinc-400">Cost (Points)</span>
                      <input
                        type="number"
                        min={1}
                        value={selectedReward.cost}
                        onChange={(e) =>
                          updateRewardAndSave(selectedReward.id, {
                            cost: Math.max(1, Number(e.target.value) || 1),
                          })
                        }
                        className="w-full px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 font-mono"
                      />
                    </label>
                  </div>

                  {/* Prompt + Require Input */}
                  <div className="space-y-2 text-xs">
                    <label className="block space-y-1">
                      <span className="text-[11px] text-zinc-400">
                        Viewer Description / Prompt
                      </span>
                      <input
                        maxLength={200}
                        value={selectedReward.prompt}
                        onChange={(e) =>
                          updateRewardLocal(selectedReward.id, { prompt: e.target.value })
                        }
                        onBlur={() => saveConfig(cfg)}
                        placeholder="Shown to viewers when redeeming on Twitch..."
                        className="w-full px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10"
                      />
                    </label>
                    <label className="inline-flex items-center gap-2 text-[11px] text-zinc-300 cursor-pointer">
                      <input
                        type="checkbox"
                        checked={selectedReward.require_input}
                        onChange={(e) =>
                          updateRewardAndSave(selectedReward.id, {
                            require_input: e.target.checked,
                          })
                        }
                        className="accent-purple-500"
                      />
                      Require viewer to enter text (e.g. for TTS, Pick My Hero, Jukebox request)
                    </label>
                  </div>

                  {/* Automation Action */}
                  <div className="p-3 rounded-lg bg-[#0d1017] border border-white/[0.08] space-y-2.5 text-xs">
                    <label className="block space-y-1">
                      <span className="text-[11px] font-semibold text-indigo-300">
                        Automatic Action When Redeemed
                      </span>
                      <select
                        value={selectedReward.action_type}
                        onChange={(e) => {
                          const nextType = e.target.value;
                          const defaultTarget =
                            nextType === "sound_alert"
                              ? selectedReward.action_target || "chime"
                              : nextType === "tts_alert"
                              ? selectedReward.action_target || "$(user) says: $(query)"
                              : nextType === "obs_scene"
                              ? selectedReward.action_target || "Facecam"
                              : selectedReward.action_target;
                          void updateRewardAndSave(selectedReward.id, {
                            action_type: nextType,
                            action_target: defaultTarget,
                          });
                        }}
                        className="w-full px-2.5 py-1.5 rounded-lg bg-[#131720] border border-white/10"
                      >
                        <option value="skip_song">Skip Current Song (Spotify / YT Music)</option>
                        <option value="mute_mic">Mute AI Mic (Auto-Unmutes)</option>
                        <option value="tts_alert">Speak Viewer Message (TTS Alert)</option>
                        <option value="sound_alert">Play Studio Sound Alert (Chime / Fanfare)</option>
                        <option value="obs_scene">Switch OBS Scene (Auto-Reverts)</option>
                        <option value="none">Chat Reply Only (No PC Action)</option>
                      </select>
                    </label>

                    {selectedReward.action_type === "sound_alert" && (
                      <label className="block space-y-1">
                        <span className="text-[11px] text-zinc-400">Alert Sound Style</span>
                        <select
                          value={selectedReward.action_target || "chime"}
                          onChange={(e) =>
                            updateRewardAndSave(selectedReward.id, {
                              action_target: e.target.value,
                            })
                          }
                          className="w-full px-2.5 py-1.5 rounded-lg bg-[#131720] border border-white/10"
                        >
                          <option value="chime">Studio Bell Chime</option>
                          <option value="fanfare">Victory Fanfare (Great for 1st!)</option>
                          <option value="hype">Hype Synth Burst</option>
                          <option value="retro">Retro 8-Bit Power-Up</option>
                        </select>
                      </label>
                    )}

                    {selectedReward.action_type === "tts_alert" && (
                      <label className="block space-y-1">
                        <span className="text-[11px] text-zinc-400">TTS Spoken Template</span>
                        <input
                          value={selectedReward.action_target}
                          onChange={(e) =>
                            updateRewardLocal(selectedReward.id, {
                              action_target: e.target.value,
                            })
                          }
                          onBlur={() => saveConfig(cfg)}
                          placeholder="$(user) says: $(query)"
                          className="w-full px-2.5 py-1.5 rounded-lg bg-[#131720] border border-white/10"
                        />
                      </label>
                    )}

                    {(selectedReward.action_type === "mute_mic" ||
                      selectedReward.action_type === "obs_scene") && (
                      <div className="grid grid-cols-2 gap-2">
                        <label className="space-y-1">
                          <span className="text-[11px] text-zinc-400">Duration (sec)</span>
                          <input
                            type="number"
                            min={1}
                            max={300}
                            value={selectedReward.action_duration_secs}
                            onChange={(e) =>
                              updateRewardAndSave(selectedReward.id, {
                                action_duration_secs: Math.max(1, Number(e.target.value) || 10),
                              })
                            }
                            className="w-full px-2 py-1 rounded-lg bg-[#131720] border border-white/10"
                          />
                        </label>
                        {selectedReward.action_type === "obs_scene" && (
                          <label className="space-y-1">
                            <span className="text-[11px] text-zinc-400">Exact OBS Scene</span>
                            <input
                              value={selectedReward.action_target}
                              onChange={(e) =>
                                updateRewardLocal(selectedReward.id, {
                                  action_target: e.target.value,
                                })
                              }
                              onBlur={() => saveConfig(cfg)}
                              placeholder="Facecam"
                              className="w-full px-2 py-1 rounded-lg bg-[#131720] border border-white/10"
                            />
                          </label>
                        )}
                      </div>
                    )}
                  </div>

                  {/* Cooldown & Per-Stream Limits (matches Twitch Creator Dashboard) */}
                  <div className="grid grid-cols-3 gap-2 text-xs">
                    <label className="space-y-1">
                      <span className="text-[10px] text-zinc-400">Cooldown (sec)</span>
                      <input
                        type="number"
                        min={0}
                        max={86400}
                        value={selectedReward.cooldown_secs}
                        onChange={(e) =>
                          updateRewardAndSave(selectedReward.id, {
                            cooldown_secs: Math.max(0, Number(e.target.value) || 0),
                          })
                        }
                        className="w-full px-2 py-1 rounded-lg bg-[#0d1017] border border-white/10 font-mono"
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[10px] text-zinc-400">Max / Stream</span>
                      <input
                        type="number"
                        min={0}
                        max={10000}
                        value={selectedReward.max_per_stream ?? 0}
                        onChange={(e) =>
                          updateRewardAndSave(selectedReward.id, {
                            max_per_stream: Math.max(0, Number(e.target.value) || 0),
                          })
                        }
                        title="0 = unlimited"
                        className="w-full px-2 py-1 rounded-lg bg-[#0d1017] border border-white/10 font-mono"
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[10px] text-zinc-400">Max / User</span>
                      <input
                        type="number"
                        min={0}
                        max={1000}
                        value={selectedReward.max_per_user_per_stream ?? 0}
                        onChange={(e) =>
                          updateRewardAndSave(selectedReward.id, {
                            max_per_user_per_stream: Math.max(0, Number(e.target.value) || 0),
                          })
                        }
                        title="0 = unlimited"
                        className="w-full px-2 py-1 rounded-lg bg-[#0d1017] border border-white/10 font-mono"
                      />
                    </label>
                  </div>

                  {/* Chat Reply + Fallback !redeem key */}
                  <div className="grid grid-cols-1 sm:grid-cols-3 gap-2 text-xs">
                    <label className="sm:col-span-2 space-y-1">
                      <span className="text-[11px] text-zinc-400">Chat Confirmation Reply</span>
                      <input
                        value={selectedReward.chat_reply}
                        onChange={(e) =>
                          updateRewardLocal(selectedReward.id, { chat_reply: e.target.value })
                        }
                        onBlur={() => saveConfig(cfg)}
                        className="w-full px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10"
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[11px] text-zinc-400">!redeem Key</span>
                      <input
                        value={selectedReward.redeem_key}
                        onChange={(e) =>
                          updateRewardLocal(selectedReward.id, { redeem_key: e.target.value })
                        }
                        onBlur={() => saveConfig(cfg)}
                        className="w-full px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 font-mono"
                      />
                    </label>
                  </div>

                  {/* Status & Twitch Sync Action Row */}
                  <div className="pt-2.5 border-t border-white/[0.08] space-y-2">
                    <div className="flex flex-wrap items-center gap-2">
                      <button
                        type="button"
                        disabled={!tw.connected || syncingRewardId === selectedReward.id}
                        onClick={() => handleSyncRewardToTwitch(selectedReward)}
                        className="flex-1 inline-flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg bg-purple-600 hover:bg-purple-500 disabled:opacity-40 text-xs font-bold text-white transition"
                        title={
                          tw.connected
                            ? "Create or update this reward directly on your Twitch Channel Points"
                            : "Connect Twitch in Stream Control & Accounts first"
                        }
                      >
                        <Link2 className="w-3.5 h-3.5" />
                        {syncingRewardId === selectedReward.id
                          ? "Syncing..."
                          : selectedReward.twitch_reward_id
                          ? "Update on Twitch"
                          : "Push to Twitch Channel Points"}
                      </button>

                      <button
                        type="button"
                        onClick={() =>
                          updateRewardAndSave(selectedReward.id, {
                            is_paused: !selectedReward.is_paused,
                          })
                        }
                        className={`inline-flex items-center gap-1 px-2.5 py-2 rounded-lg text-xs font-bold border transition ${
                          selectedReward.is_paused
                            ? "bg-amber-500/20 border-amber-400/45 text-amber-200"
                            : "bg-white/5 border-white/10 text-zinc-300 hover:bg-white/10"
                        }`}
                        title="Pause redemptions temporarily without disabling the tile"
                      >
                        <Pause className="w-3.5 h-3.5" />
                        {selectedReward.is_paused ? "Paused" : "Pause"}
                      </button>

                      <button
                        type="button"
                        onClick={() =>
                          updateRewardAndSave(selectedReward.id, {
                            enabled: !selectedReward.enabled,
                          })
                        }
                        className={`px-2.5 py-2 rounded-lg text-xs font-bold border ${
                          selectedReward.enabled
                            ? "bg-emerald-500/15 border-emerald-500/35 text-emerald-300"
                            : "bg-zinc-800 border-white/10 text-zinc-400"
                        }`}
                      >
                        {selectedReward.enabled ? "ON" : "OFF"}
                      </button>
                    </div>

                    <div className="flex items-center justify-between gap-2 text-[11px]">
                      {selectedReward.twitch_reward_id ? (
                        <button
                          type="button"
                          disabled={!tw.connected || syncingRewardId === selectedReward.id}
                          onClick={() => handleDeleteRewardFromTwitch(selectedReward)}
                          className="inline-flex items-center gap-1 text-amber-300 hover:text-amber-200 disabled:opacity-40"
                        >
                          <Unlink className="w-3 h-3" /> Delete from Twitch
                        </button>
                      ) : (
                        <span className="text-zinc-500">Not pushed to Twitch yet</span>
                      )}

                      <button
                        type="button"
                        onClick={() => {
                          const remaining = cfg.rewards.filter((r) => r.id !== selectedReward.id);
                          setSelectedRewardId(remaining[0]?.id ?? null);
                          void saveConfig({ ...cfg, rewards: remaining });
                        }}
                        className="inline-flex items-center gap-1 text-rose-300 hover:text-rose-200"
                      >
                        <Trash2 className="w-3 h-3" /> Delete Local Tile
                      </button>
                    </div>
                  </div>
                </>
              ) : (
                <div className="text-xs text-zinc-500 py-8 text-center">
                  Select a Channel Points tile on the left to customize it.
                </div>
              )}
            </div>
          </div>

          {/* Redemption Activity Log */}
          <div className="bg-[#131720] border border-white/10 rounded-xl p-4 space-y-2">
            <div className="text-xs font-bold text-zinc-200">Recent Redemptions</div>
            {snapshot.recent_redemptions.length === 0 ? (
              <div className="text-xs text-zinc-500">
                No redemptions yet. Select any tile above and click <strong>Test Live</strong> to try Skip Song, Mute Mic, TTS, or Sound FX!
              </div>
            ) : (
              <div className="space-y-1.5 max-h-44 overflow-y-auto">
                {snapshot.recent_redemptions.slice(0, 15).map((r) => (
                  <div
                    key={r.id}
                    className="flex flex-wrap items-center justify-between gap-2 px-3 py-1.5 rounded-lg bg-white/[0.03] text-xs"
                  >
                    <div>
                      <span className="font-bold text-white">{r.user}</span>{" "}
                      <span className="text-zinc-400">redeemed</span>{" "}
                      <span className="font-semibold text-purple-300">{r.reward_title}</span>
                      {r.user_input && (
                        <span className="text-zinc-300 italic"> &ldquo;{r.user_input}&rdquo;</span>
                      )}
                    </div>
                    <div className="flex items-center gap-2 text-[11px]">
                      <span className="text-zinc-400">{r.detail}</span>
                      <span
                        className={`px-1.5 py-0.5 rounded font-bold uppercase text-[10px] ${
                          r.status === "refunded"
                            ? "bg-rose-500/20 text-rose-300"
                            : "bg-emerald-500/20 text-emerald-300"
                        }`}
                      >
                        {r.status}
                      </span>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* Secondary Collapsible: Universal Chat Loyalty Points (YouTube / Kick / Non-Affiliates) */}
          <div className="bg-[#131720] border border-white/10 rounded-xl overflow-hidden">
            <button
              type="button"
              onClick={() => setShowLoyaltyDrawer((v) => !v)}
              className="w-full flex items-center justify-between px-4 py-3 text-left hover:bg-white/[0.02] transition"
            >
              <div className="flex items-center gap-2 text-xs font-bold text-amber-300">
                <Coins className="w-4 h-4" />
                <span>
                  Universal Chat Loyalty Points (for YouTube, Kick &amp; Non-Affiliates — !points / !redeem / !top)
                </span>
              </div>
              <div className="flex items-center gap-2 text-[11px] text-zinc-400">
                <span>{snapshot.total_viewers} viewers tracked</span>
                {showLoyaltyDrawer ? (
                  <ChevronUp className="w-4 h-4" />
                ) : (
                  <ChevronDown className="w-4 h-4" />
                )}
              </div>
            </button>

            {showLoyaltyDrawer && (
              <div className="p-4 pt-1 border-t border-white/[0.06] grid grid-cols-1 lg:grid-cols-2 gap-4">
                <div className="space-y-3">
                  <div className="flex items-center justify-between">
                    <span className="text-[11px] text-zinc-400">
                      Lets YouTube &amp; Kick viewers earn {cfg.loyalty.currency_name} and trigger the same tiles via{" "}
                      <span className="font-mono text-zinc-200">!redeem &lt;key&gt;</span>.
                    </span>
                    <button
                      type="button"
                      onClick={() =>
                        saveConfig({
                          ...cfg,
                          loyalty: { ...cfg.loyalty, enabled: !cfg.loyalty.enabled },
                        })
                      }
                      className={`px-2.5 py-1 rounded-lg text-[11px] font-bold border ${
                        cfg.loyalty.enabled
                          ? "bg-emerald-500/15 border-emerald-500/35 text-emerald-300"
                          : "bg-zinc-800 border-white/10 text-zinc-400"
                      }`}
                    >
                      {cfg.loyalty.enabled ? "Earning ON" : "Earning OFF"}
                    </button>
                  </div>
                  <div className="grid grid-cols-2 gap-2.5 text-xs">
                    <label className="space-y-1">
                      <span className="text-[11px] text-zinc-400">Currency Name</span>
                      <input
                        value={cfg.loyalty.currency_name}
                        onChange={(e) =>
                          setSnapshot((prev) =>
                            prev
                              ? {
                                  ...prev,
                                  config: {
                                    ...prev.config,
                                    loyalty: {
                                      ...prev.config.loyalty,
                                      currency_name: e.target.value,
                                    },
                                  },
                                }
                              : prev
                          )
                        }
                        onBlur={() => saveConfig(cfg)}
                        className="w-full px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10"
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[11px] text-zinc-400">Points / Chat Msg</span>
                      <input
                        type="number"
                        min={1}
                        max={10000}
                        value={cfg.loyalty.points_per_message}
                        onChange={(e) =>
                          saveConfig({
                            ...cfg,
                            loyalty: {
                              ...cfg.loyalty,
                              points_per_message: Number(e.target.value) || 5,
                            },
                          })
                        }
                        className="w-full px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10"
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[11px] text-zinc-400">Earn Cooldown (sec)</span>
                      <input
                        type="number"
                        min={5}
                        max={600}
                        value={cfg.loyalty.message_cooldown_secs}
                        onChange={(e) =>
                          saveConfig({
                            ...cfg,
                            loyalty: {
                              ...cfg.loyalty,
                              message_cooldown_secs: Number(e.target.value) || 30,
                            },
                          })
                        }
                        className="w-full px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10"
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[11px] text-zinc-400">Sub Multiplier</span>
                      <input
                        type="number"
                        step={0.5}
                        min={1}
                        max={10}
                        value={cfg.loyalty.sub_multiplier}
                        onChange={(e) =>
                          saveConfig({
                            ...cfg,
                            loyalty: {
                              ...cfg.loyalty,
                              sub_multiplier: Number(e.target.value) || 2,
                            },
                          })
                        }
                        className="w-full px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10"
                      />
                    </label>
                  </div>
                </div>

                <div className="space-y-2.5">
                  <div className="flex gap-2">
                    <input
                      value={grantUser}
                      onChange={(e) => setGrantUser(e.target.value)}
                      placeholder="Viewer username"
                      className="flex-1 px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
                    />
                    <input
                      type="number"
                      value={grantDelta}
                      onChange={(e) => setGrantDelta(Number(e.target.value))}
                      className="w-24 px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
                    />
                    <button
                      type="button"
                      onClick={handleGrantPoints}
                      disabled={!grantUser.trim()}
                      className="px-3 py-1.5 rounded-lg bg-amber-600/80 hover:bg-amber-500 disabled:opacity-50 text-xs font-bold text-white"
                    >
                      Grant
                    </button>
                  </div>
                  <div className="max-h-32 overflow-y-auto space-y-1 text-xs">
                    {snapshot.top_viewers.length === 0 ? (
                      <div className="text-zinc-500 text-[11px]">
                        No viewer balances yet. Chat or use the Command Tester to earn points!
                      </div>
                    ) : (
                      snapshot.top_viewers.slice(0, 8).map((v, idx) => (
                        <div
                          key={v.username}
                          className="flex items-center justify-between px-2.5 py-1 rounded bg-white/[0.03]"
                        >
                          <span className="font-semibold text-zinc-200">
                            {idx + 1}. {v.display_name}{" "}
                            <span className="text-[10px] text-zinc-500">({v.platform})</span>
                          </span>
                          <span className="font-mono font-bold text-amber-300">
                            {v.points} {cfg.loyalty.currency_name}
                          </span>
                        </div>
                      ))
                    )}
                  </div>
                </div>
              </div>
            )}
          </div>
        </div>
      )}

      {/* SUB-TAB 2: COMMANDS */}
      {subTab === "commands" && (
        <div className="space-y-4">
          {/* Live Simulator */}
          <div className="bg-[#131720] border border-indigo-500/25 rounded-xl p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="text-xs font-bold text-indigo-300 flex items-center gap-1.5">
                <Sparkles className="w-3.5 h-3.5" />
                Live Command &amp; Platform Isolation Tester
              </div>
              <div className="flex items-center gap-3 text-[11px] text-zinc-400">
                <label className="inline-flex items-center gap-1.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={cfg.allow_mod_chat_crud}
                    onChange={(e) =>
                      saveConfig({ ...cfg, allow_mod_chat_crud: e.target.checked })
                    }
                    className="accent-indigo-500"
                  />
                  Mods can use !addcom / !editcom / !delcom
                </label>
                <button
                  type="button"
                  onClick={async () => {
                    const snap = await invoke<BotSnapshot>("reset_bot_counters");
                    botSnapshotCache = snap;
                    setSnapshot(snap);
                    setBanner({ ok: true, msg: "Reset all command counters & usage stats." });
                  }}
                  className="inline-flex items-center gap-1 px-2 py-1 rounded bg-white/5 hover:bg-white/10 text-zinc-300"
                >
                  <RotateCcw className="w-3 h-3" /> Reset Counters
                </button>
              </div>
            </div>

            <div className="flex flex-wrap gap-2">
              <select
                value={simPlatform}
                onChange={(e) => setSimPlatform(e.target.value)}
                className="px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs text-zinc-100"
              >
                <option value="twitch">Twitch Chat</option>
                <option value="yt-h">YT Horizontal</option>
                <option value="yt-v">YT Shorts</option>
                <option value="kick">Kick Chat</option>
              </select>
              <input
                value={simUser}
                onChange={(e) => setSimUser(e.target.value)}
                placeholder="Viewer name"
                className="w-32 px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs text-zinc-100"
              />
              <select
                value={simRole}
                onChange={(e) => setSimRole(e.target.value)}
                className="px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs text-zinc-100"
              >
                <option value="everyone">Viewer</option>
                <option value="sub">Subscriber</option>
                <option value="vip">VIP</option>
                <option value="mod">Moderator</option>
                <option value="broadcaster">Broadcaster</option>
              </select>
              <input
                value={simText}
                onChange={(e) => setSimText(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleSimulateChat();
                }}
                placeholder="Try !song, !uptime, !roll, !deaths, !points, or !addcom !hi Hello $(user)!"
                className="flex-1 min-w-[200px] px-3 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs text-zinc-100"
              />
              <button
                type="button"
                onClick={handleSimulateChat}
                className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-xs font-bold text-white transition"
              >
                <Send className="w-3.5 h-3.5" /> Test
              </button>
            </div>
            {simResult && (
              <div className="px-3 py-2 rounded-lg bg-indigo-500/10 border border-indigo-400/25 text-xs font-mono text-indigo-200">
                Reply routed ONLY to [{simPlatform.toUpperCase()}]: {simResult.text}
              </div>
            )}
            <div className="text-[11px] text-zinc-400">
              Variables:{" "}
              <span className="font-mono text-zinc-300">
                $(user) $(touser) $(1) $(query) $(count +1) $(nowplaying) $(song) $(artist) $(uptime) $(random 1 100) $(pick A|B|C) $(points) $(currency)
              </span>
            </div>
          </div>

          {/* Add Command Form */}
          <div className="bg-[#131720] border border-white/10 rounded-xl p-4 space-y-3">
            <div className="text-xs font-bold text-zinc-200">Add Custom Command</div>
            <div className="grid grid-cols-1 md:grid-cols-6 gap-2">
              <input
                value={newCmdTrigger}
                onChange={(e) => setNewCmdTrigger(e.target.value)}
                placeholder="!socials"
                className="px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
              />
              <input
                value={newCmdAliases}
                onChange={(e) => setNewCmdAliases(e.target.value)}
                placeholder="Aliases (!links, !ig)"
                className="px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
              />
              <input
                value={newCmdResponse}
                onChange={(e) => setNewCmdResponse(e.target.value)}
                placeholder="Response message with $(variables)..."
                className="md:col-span-2 px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
              />
              <select
                value={newCmdPerm}
                onChange={(e) => setNewCmdPerm(e.target.value)}
                className="px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
              >
                <option value="everyone">Everyone</option>
                <option value="sub">Subscribers</option>
                <option value="vip">VIP+</option>
                <option value="mod">Moderators</option>
                <option value="broadcaster">Broadcaster</option>
              </select>
              <button
                type="button"
                onClick={handleAddCommand}
                disabled={saving || !newCmdTrigger.trim() || !newCmdResponse.trim()}
                className="inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-xs font-bold text-white transition"
              >
                <Plus className="w-3.5 h-3.5" /> Add
              </button>
            </div>
            <div className="flex items-center gap-4 text-[11px] text-zinc-400">
              <label className="flex items-center gap-1.5">
                Global CD (s):
                <input
                  type="number"
                  min={0}
                  max={3600}
                  value={newCmdGlobalCd}
                  onChange={(e) => setNewCmdGlobalCd(Number(e.target.value))}
                  className="w-16 px-2 py-0.5 rounded bg-[#0d1017] border border-white/10 text-zinc-100"
                />
              </label>
              <label className="flex items-center gap-1.5">
                User CD (s):
                <input
                  type="number"
                  min={0}
                  max={3600}
                  value={newCmdUserCd}
                  onChange={(e) => setNewCmdUserCd(Number(e.target.value))}
                  className="w-16 px-2 py-0.5 rounded bg-[#0d1017] border border-white/10 text-zinc-100"
                />
              </label>
            </div>
          </div>

          {/* Commands Table */}
          <div className="bg-[#131720] border border-white/10 rounded-xl divide-y divide-white/[0.06]">
            {cfg.commands.map((cmd) => (
              <div
                key={cmd.id}
                className="p-3.5 flex flex-col md:flex-row md:items-center gap-3 justify-between"
              >
                <div className="flex-1 min-w-0 space-y-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-mono text-xs font-bold text-indigo-300">
                      {cmd.trigger}
                    </span>
                    {cmd.aliases.length > 0 && (
                      <span className="text-[10px] font-mono text-zinc-400">
                        ({cmd.aliases.join(", ")})
                      </span>
                    )}
                    <span className="text-[10px] uppercase tracking-wider px-1.5 py-0.5 rounded bg-white/5 text-zinc-300">
                      {cmd.permission}
                    </span>
                    <span className="text-[10px] text-zinc-500">
                      CD: {cmd.cooldown_global_secs}s / {cmd.cooldown_user_secs}s • Uses: {cmd.uses}
                      {cmd.counter !== 0 ? ` • Count: ${cmd.counter}` : ""}
                    </span>
                  </div>
                  <input
                    value={cmd.response}
                    onChange={(e) => {
                      const val = e.target.value;
                      setSnapshot((prev) =>
                        prev
                          ? {
                              ...prev,
                              config: {
                                ...prev.config,
                                commands: prev.config.commands.map((c) =>
                                  c.id === cmd.id ? { ...c, response: val } : c
                                ),
                              },
                            }
                          : prev
                      );
                    }}
                    onBlur={() => saveConfig(cfg)}
                    className="w-full px-2.5 py-1 rounded-lg bg-[#0d1017] border border-white/[0.08] text-xs text-zinc-200 focus:border-indigo-400/50 outline-none"
                  />
                </div>
                <div className="flex items-center gap-2 flex-shrink-0">
                  <button
                    type="button"
                    onClick={() =>
                      saveConfig({
                        ...cfg,
                        commands: cfg.commands.map((c) =>
                          c.id === cmd.id ? { ...c, enabled: !c.enabled } : c
                        ),
                      })
                    }
                    className={`px-2.5 py-1 rounded-lg text-[11px] font-bold border ${
                      cmd.enabled
                        ? "bg-emerald-500/15 border-emerald-500/35 text-emerald-300"
                        : "bg-zinc-800 border-white/10 text-zinc-400"
                    }`}
                  >
                    {cmd.enabled ? "ON" : "OFF"}
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      saveConfig({
                        ...cfg,
                        commands: cfg.commands.filter((c) => c.id !== cmd.id),
                      })
                    }
                    className="p-1.5 rounded-lg bg-rose-500/10 hover:bg-rose-500/20 text-rose-300 border border-rose-500/25"
                    title="Delete command"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {/* SUB-TAB 3: SMART TIMERS (PER-PLATFORM TARGETING) */}
      {subTab === "timers" && (
        <div className="space-y-4">
          <div className="bg-[#131720] border border-white/10 rounded-xl p-4 space-y-3">
            <div className="text-xs font-bold text-zinc-200">
              Add Smart Anti-Spam Timer (requires BOTH interval AND chat activity before posting)
            </div>
            <div className="grid grid-cols-1 md:grid-cols-6 gap-2">
              <input
                value={newTimerName}
                onChange={(e) => setNewTimerName(e.target.value)}
                placeholder="Timer name"
                className="px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
              />
              <input
                value={newTimerMsg}
                onChange={(e) => setNewTimerMsg(e.target.value)}
                placeholder="Message to post in chat..."
                className="md:col-span-3 px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
              />
              <div className="flex gap-1.5">
                <input
                  type="number"
                  min={1}
                  max={240}
                  value={newTimerInterval}
                  onChange={(e) => setNewTimerInterval(Number(e.target.value))}
                  title="Interval in minutes"
                  className="w-1/2 px-2 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
                />
                <input
                  type="number"
                  min={0}
                  max={500}
                  value={newTimerMinLines}
                  onChange={(e) => setNewTimerMinLines(Number(e.target.value))}
                  title="Minimum chat lines"
                  className="w-1/2 px-2 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
                />
              </div>
              <button
                type="button"
                onClick={handleAddTimer}
                disabled={saving || !newTimerName.trim() || !newTimerMsg.trim()}
                className="inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-xs font-bold text-white"
              >
                <Plus className="w-3.5 h-3.5" /> Add
              </button>
            </div>
            <div className="flex flex-wrap items-center gap-2 text-[11px]">
              <span className="text-zinc-400">Post timer ONLY to:</span>
              {TIMER_PLATFORMS.map((p) => {
                const checked = newTimerPlatforms.includes(p.id);
                return (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => {
                      setNewTimerPlatforms((cur) => {
                        const next = cur.includes(p.id)
                          ? cur.filter((x) => x !== p.id)
                          : [...cur, p.id];
                        return next.length > 0 ? next : cur;
                      });
                    }}
                    className={`px-2.5 py-1 rounded-lg border text-[11px] font-bold transition ${
                      checked
                        ? p.activeClass
                        : "bg-white/[0.03] border-white/10 text-zinc-500 hover:text-zinc-300"
                    }`}
                  >
                    {p.label}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="bg-[#131720] border border-white/10 rounded-xl divide-y divide-white/[0.06]">
            {cfg.timers.map((t) => {
              const targets = t.target_platforms?.length ? t.target_platforms : ["twitch"];
              return (
                <div key={t.id} className="p-4 flex flex-wrap items-center justify-between gap-3">
                  <div className="flex-1 min-w-0 space-y-1.5">
                    <div className="text-xs font-bold text-white flex flex-wrap items-center gap-2">
                      <span>{t.name}</span>
                      <span className="text-[10px] font-mono text-zinc-400">
                        Every {t.interval_mins}m • Min {t.min_chat_lines} chat lines
                      </span>
                    </div>
                    <div className="text-xs text-zinc-300">{t.message}</div>
                    <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                      <span className="text-[10px] text-zinc-500">Targets:</span>
                      {TIMER_PLATFORMS.map((p) => {
                        const active = targets.includes(p.id);
                        return (
                          <button
                            key={p.id}
                            type="button"
                            onClick={() => toggleTimerPlatform(t, p.id)}
                            className={`px-2 py-0.5 rounded border text-[10px] font-bold transition ${
                              active
                                ? p.activeClass
                                : "bg-white/[0.02] border-white/10 text-zinc-500 hover:text-zinc-300"
                            }`}
                          >
                            {p.label}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() =>
                        saveConfig({
                          ...cfg,
                          timers: cfg.timers.map((x) =>
                            x.id === t.id ? { ...x, enabled: !x.enabled } : x
                          ),
                        })
                      }
                      className={`px-2.5 py-1 rounded-lg text-[11px] font-bold border ${
                        t.enabled
                          ? "bg-emerald-500/15 border-emerald-500/35 text-emerald-300"
                          : "bg-zinc-800 border-white/10 text-zinc-400"
                      }`}
                    >
                      {t.enabled ? "ACTIVE" : "PAUSED"}
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        saveConfig({
                          ...cfg,
                          timers: cfg.timers.filter((x) => x.id !== t.id),
                        })
                      }
                      className="p-1.5 rounded-lg bg-rose-500/10 hover:bg-rose-500/20 text-rose-300 border border-rose-500/25"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {/* SUB-TAB 4: STREAM CONTROL & ACCOUNTS (TWITCH + YOUTUBE SINGLE-ACCOUNT + OBS) */}
      {subTab === "accounts" && (
        <div className="space-y-4">
          <div className="px-4 py-3 rounded-xl bg-indigo-500/10 border border-indigo-400/25 text-xs text-indigo-100">
            <strong>Single-Account Mode + Strict Platform Isolation:</strong> Replies post directly under your own connected channel account (no extra bot account required). Commands from{" "}
            <strong>Twitch</strong> reply ONLY to Twitch, <strong>YT Horizontal</strong> ONLY to YT Horizontal, and{" "}
            <strong>YT Shorts</strong> ONLY to YT Shorts.
          </div>

          {/* TWITCH CONNECTION */}
          <div className="bg-[#131720] border border-purple-500/30 rounded-xl p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <div className="text-xs font-bold text-purple-200 flex items-center gap-2">
                  <Tv className="w-4 h-4 text-purple-400" />
                  Twitch Account Connection (Device Code Flow)
                </div>
                <p className="text-[11px] text-zinc-400 mt-0.5">
                  Powers Twitch Channel Points tiles, Twitch chat replies, and live Title &amp; Category control. Encrypted locally on your PC — never exported in backups.
                </p>
              </div>
              {tw.connected && (
                <button
                  type="button"
                  onClick={handleDisconnectTwitch}
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-rose-500/15 hover:bg-rose-500/25 border border-rose-500/35 text-xs font-bold text-rose-200"
                >
                  <Unlink className="w-3.5 h-3.5" /> Disconnect
                </button>
              )}
            </div>

            {tw.connected ? (
              <div className="flex flex-wrap items-center justify-between gap-3 px-3.5 py-2.5 rounded-lg bg-purple-500/10 border border-purple-400/25 text-xs">
                <div className="flex flex-wrap items-center gap-2">
                  <CheckCircle2 className="w-4 h-4 text-emerald-400" />
                  <span>
                    Signed in as <strong>{tw.display_name}</strong> (@{tw.login})
                  </span>
                  <span
                    className={`px-2 py-0.5 rounded text-[10px] font-bold ${
                      tw.eventsub_connected
                        ? "bg-emerald-500/20 text-emerald-300"
                        : "bg-amber-500/20 text-amber-200"
                    }`}
                  >
                    {tw.eventsub_connected
                      ? "EventSub Channel Points LIVE"
                      : "EventSub Standby (Affiliate+ for native points)"}
                  </span>
                </div>
                <label className="inline-flex items-center gap-1.5 text-[11px] text-zinc-300 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={cfg.auto_reply_twitch}
                    onChange={(e) =>
                      saveConfig({ ...cfg, auto_reply_twitch: e.target.checked })
                    }
                    className="accent-purple-500"
                  />
                  Auto-send bot replies to Twitch chat
                </label>
              </div>
            ) : (
              <div className="space-y-3">
                <div className="flex flex-wrap gap-2">
                  <input
                    value={clientIdInput}
                    onChange={(e) => setClientIdInput(e.target.value)}
                    placeholder="Paste Public Twitch Client ID (from dev.twitch.tv/console — Client Type: Public)"
                    className="flex-1 min-w-[260px] px-3 py-2 rounded-lg bg-[#0d1017] border border-white/10 text-xs font-mono"
                  />
                  <button
                    type="button"
                    disabled={authBusy}
                    onClick={handleStartTwitchDeviceAuth}
                    className="inline-flex items-center gap-1.5 px-4 py-2 rounded-lg bg-purple-600 hover:bg-purple-500 disabled:opacity-50 text-xs font-bold text-white"
                  >
                    <ExternalLink className="w-3.5 h-3.5" />
                    {authBusy ? "Starting..." : "Connect Twitch"}
                  </button>
                </div>

                {deviceAuth && (
                  <div className="p-3.5 rounded-xl bg-purple-600/15 border border-purple-400/40 space-y-2 text-xs">
                    <div className="font-bold text-purple-100">
                      Step 2: Enter this code at{" "}
                      <span className="underline">{deviceAuth.verification_uri}</span>
                    </div>
                    <div className="flex items-center gap-3">
                      <span className="px-4 py-1.5 rounded-lg bg-[#0d1017] border border-purple-400/50 font-mono text-lg font-extrabold tracking-widest text-white">
                        {deviceAuth.user_code}
                      </span>
                      <span className="text-[11px] text-purple-200 animate-pulse">
                        Waiting for authorization in your browser...
                      </span>
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* Twitch Live Title & Category Editor */}
            {tw.connected && (
              <div className="pt-3 border-t border-white/[0.08] space-y-2.5">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-bold text-zinc-200">
                    Twitch Live Title &amp; Category
                  </span>
                  {channelInfo && (
                    <span className="text-[11px] text-zinc-400">
                      Current Category:{" "}
                      <strong className="text-indigo-300">{channelInfo.game_name || "None"}</strong>
                    </span>
                  )}
                </div>
                <input
                  value={streamTitleInput}
                  onChange={(e) => setStreamTitleInput(e.target.value)}
                  placeholder="Enter your Twitch live stream title..."
                  className="w-full px-3 py-2 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
                />
                <div className="flex gap-2">
                  <input
                    value={catQuery}
                    onChange={(e) => setCatQuery(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void handleSearchCategories();
                    }}
                    placeholder="Search Twitch game / category (e.g. VALORANT, Just Chatting)..."
                    className="flex-1 px-3 py-2 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
                  />
                  <button
                    type="button"
                    disabled={!catQuery.trim()}
                    onClick={handleSearchCategories}
                    className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-lg bg-surface-700 hover:bg-surface-600 disabled:opacity-40 text-xs font-bold"
                  >
                    <Search className="w-3.5 h-3.5" /> Search
                  </button>
                </div>
                {catResults.length > 0 && (
                  <div className="flex flex-wrap gap-1.5">
                    {catResults.map((cat) => (
                      <button
                        key={cat.id}
                        type="button"
                        onClick={() => setSelectedCat({ id: cat.id, name: cat.name })}
                        className={`px-2.5 py-1 rounded-lg text-xs border transition ${
                          selectedCat?.id === cat.id
                            ? "bg-indigo-600/30 border-indigo-400 text-white font-bold"
                            : "bg-white/5 border-white/10 text-zinc-300 hover:bg-white/10"
                        }`}
                      >
                        {cat.name}
                      </button>
                    ))}
                  </div>
                )}
                <div className="flex items-center justify-between pt-1">
                  <span className="text-[11px] text-zinc-400">
                    Selected Category:{" "}
                    <strong className="text-zinc-200">{selectedCat?.name ?? "Unchanged"}</strong>
                  </span>
                  <button
                    type="button"
                    disabled={streamBusy}
                    onClick={handleUpdateStreamInfo}
                    className="inline-flex items-center gap-1.5 px-4 py-1.5 rounded-lg bg-purple-600 hover:bg-purple-500 disabled:opacity-40 text-xs font-bold text-white"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 ${streamBusy ? "animate-spin" : ""}`} />
                    Update Twitch Info
                  </button>
                </div>
              </div>
            )}
          </div>

          {/* YOUTUBE SINGLE-ACCOUNT CONNECTION (LOOPBACK PKCE) */}
          <div className="bg-[#131720] border border-red-500/30 rounded-xl p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <div className="text-xs font-bold text-red-200 flex items-center gap-2">
                  <Youtube className="w-4 h-4 text-red-400" />
                  YouTube Account Connection (Single-Account Loopback Sign-In)
                </div>
                <p className="text-[11px] text-zinc-400 mt-0.5">
                  Reading chat uses zero API quota. Sending replies (strictly isolated between Horizontal &amp; Shorts) and editing live stream titles use your own Google Desktop OAuth app.
                </p>
              </div>
              {yt.connected && (
                <button
                  type="button"
                  onClick={handleDisconnectYouTube}
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-rose-500/15 hover:bg-rose-500/25 border border-rose-500/35 text-xs font-bold text-rose-200"
                >
                  <Unlink className="w-3.5 h-3.5" /> Disconnect
                </button>
              )}
            </div>

            {yt.connected ? (
              <div className="space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-3 px-3.5 py-2.5 rounded-lg bg-red-500/10 border border-red-400/25 text-xs">
                  <div className="flex items-center gap-2">
                    <CheckCircle2 className="w-4 h-4 text-emerald-400" />
                    <span>
                      Signed in as <strong>{yt.channel_title}</strong>
                    </span>
                  </div>
                  <label className="inline-flex items-center gap-1.5 text-[11px] text-zinc-300 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={cfg.auto_reply_youtube ?? true}
                      onChange={(e) =>
                        saveConfig({ ...cfg, auto_reply_youtube: e.target.checked })
                      }
                      className="accent-red-500"
                    />
                    Auto-send bot replies to YouTube chat (YT-H &amp; YT-V isolated)
                  </label>
                </div>

                {/* Daily Free Quota Meter */}
                <div className="space-y-1">
                  <div className="flex items-center justify-between text-[11px]">
                    <span className="text-zinc-400">
                      Daily Free YouTube API Quota (50 units per reply • reading chat is 0 units)
                    </span>
                    <span className="font-mono font-bold text-zinc-200">
                      {(yt.quota_used_today || 0).toLocaleString()} /{" "}
                      {(yt.quota_daily_limit || 10000).toLocaleString()} units ({ytQuotaPct}%)
                    </span>
                  </div>
                  <div className="h-1.5 w-full rounded-full bg-white/10 overflow-hidden">
                    <div
                      className={`h-full transition-all ${
                        ytQuotaPct > 85
                          ? "bg-rose-500"
                          : ytQuotaPct > 60
                          ? "bg-amber-400"
                          : "bg-emerald-400"
                      }`}
                      style={{ width: `${ytQuotaPct}%` }}
                    />
                  </div>
                </div>

                {/* YouTube Live Title & Description Editor */}
                <div className="pt-3 border-t border-white/[0.08] space-y-2.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-bold text-zinc-200">
                      YouTube Live Broadcast Title &amp; Description
                    </span>
                    <button
                      type="button"
                      onClick={loadYouTubeBroadcasts}
                      className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-white/5 hover:bg-white/10 text-[11px] font-semibold text-zinc-300"
                    >
                      <RefreshCw className="w-3 h-3" /> Refresh Broadcasts
                    </button>
                  </div>

                  {ytBroadcasts.length === 0 ? (
                    <div className="text-[11px] text-zinc-500">
                      No active or upcoming YouTube live broadcasts found right now. Start or schedule a stream in YouTube Studio, then click Refresh Broadcasts.
                    </div>
                  ) : (
                    <div className="space-y-2">
                      <select
                        value={selectedYtBroadcastId}
                        onChange={(e) => {
                          const id = e.target.value;
                          setSelectedYtBroadcastId(id);
                          const found = ytBroadcasts.find((b) => b.id === id);
                          if (found) {
                            setYtTitleInput(found.title);
                            setYtDescInput(found.description);
                          }
                        }}
                        className="w-full px-3 py-2 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
                      >
                        {ytBroadcasts.map((b) => (
                          <option key={b.id} value={b.id}>
                            [{b.life_cycle_status.toUpperCase()}] {b.title}
                          </option>
                        ))}
                      </select>
                      <input
                        maxLength={100}
                        value={ytTitleInput}
                        onChange={(e) => setYtTitleInput(e.target.value)}
                        placeholder="YouTube Live stream title..."
                        className="w-full px-3 py-2 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
                      />
                      <textarea
                        rows={2}
                        value={ytDescInput}
                        onChange={(e) => setYtDescInput(e.target.value)}
                        placeholder="Stream description..."
                        className="w-full px-3 py-2 rounded-lg bg-[#0d1017] border border-white/10 text-xs resize-none"
                      />
                      <div className="flex justify-end">
                        <button
                          type="button"
                          disabled={ytBusy || !ytTitleInput.trim()}
                          onClick={handleUpdateYouTubeBroadcast}
                          className="inline-flex items-center gap-1.5 px-4 py-1.5 rounded-lg bg-red-600 hover:bg-red-500 disabled:opacity-40 text-xs font-bold text-white"
                        >
                          <RefreshCw className={`w-3.5 h-3.5 ${ytBusy ? "animate-spin" : ""}`} />
                          Update YouTube Broadcast
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              </div>
            ) : (
              <div className="space-y-2.5">
                <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
                  <input
                    value={ytClientIdInput}
                    onChange={(e) => setYtClientIdInput(e.target.value)}
                    placeholder="Google OAuth Desktop Client ID (*.apps.googleusercontent.com)"
                    className="px-3 py-2 rounded-lg bg-[#0d1017] border border-white/10 text-xs font-mono"
                  />
                  <input
                    type="password"
                    value={ytClientSecretInput}
                    onChange={(e) => setYtClientSecretInput(e.target.value)}
                    placeholder="Google Desktop Client Secret (if required by Google Cloud)"
                    className="px-3 py-2 rounded-lg bg-[#0d1017] border border-white/10 text-xs font-mono"
                  />
                </div>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-[11px] text-zinc-500">
                    Create a free &ldquo;Desktop App&rdquo; OAuth client in Google Cloud Console with YouTube Data API v3 enabled.
                  </span>
                  <button
                    type="button"
                    disabled={ytAuthBusy}
                    onClick={handleConnectYouTube}
                    className="inline-flex items-center gap-1.5 px-4 py-2 rounded-lg bg-red-600 hover:bg-red-500 disabled:opacity-50 text-xs font-bold text-white"
                  >
                    <ExternalLink className="w-3.5 h-3.5" />
                    {ytAuthBusy ? "Waiting for browser sign-in..." : "Connect YouTube"}
                  </button>
                </div>
              </div>
            )}
          </div>

          {/* OBS WebSocket Settings for Scene Switch Rewards */}
          <div className="bg-[#131720] border border-white/10 rounded-xl p-4 space-y-2.5">
            <div className="text-xs font-bold text-zinc-200 flex items-center gap-2">
              <Lock className="w-3.5 h-3.5 text-indigo-400" />
              OBS WebSocket Connection (for OBS Scene Switch Rewards)
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <input
                type="number"
                value={cfg.obs_ws_port}
                onChange={(e) =>
                  saveConfig({ ...cfg, obs_ws_port: Number(e.target.value) || 4455 })
                }
                className="w-24 px-2.5 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs font-mono"
                title="OBS WebSocket Port (default 4455)"
              />
              <input
                type="password"
                value={obsPasswordInput}
                onChange={(e) => setObsPasswordInput(e.target.value)}
                placeholder="OBS WebSocket Password (stored encrypted locally)"
                className="flex-1 min-w-[220px] px-3 py-1.5 rounded-lg bg-[#0d1017] border border-white/10 text-xs"
              />
              <button
                type="button"
                onClick={async () => {
                  try {
                    const msg = await invoke<string>("save_bot_obs_password", {
                      password: obsPasswordInput,
                    });
                    setBanner({ ok: true, msg });
                    setObsPasswordInput("");
                  } catch (e) {
                    setBanner({ ok: false, msg: String(e) });
                  }
                }}
                className="px-3.5 py-1.5 rounded-lg bg-surface-700 hover:bg-surface-600 text-xs font-bold"
              >
                Save OBS Password
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
