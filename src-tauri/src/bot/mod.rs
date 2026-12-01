//! Unified Streamer Kit Bot, Smart Timers, Local Loyalty Points Wallet,
//! Channel Points / Reward Engine, and Full JSON Backup / Folder Sync helpers.

pub mod crypto;
pub mod twitch;
pub mod youtube;

use crate::chat::ChatMessage;
use crate::media::NowPlayingInfo;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use twitch::{TwitchClient, TwitchCustomReward, TwitchRedemptionEvent};
use youtube::YouTubeClient;

const MAX_REDEMPTION_LOG: usize = 100;
const MAX_LOYALTY_VIEWERS: usize = 50_000;
const MAX_BACKUP_BYTES: usize = 8 * 1024 * 1024; // 8 MB safety cap

static BOT_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_id(prefix: &str) -> String {
    let seq = BOT_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", Utc::now().timestamp_millis())
}

fn default_true() -> bool {
    true
}
fn default_cooldown_global() -> u64 {
    5
}
fn default_cooldown_user() -> u64 {
    15
}
fn default_permission() -> String {
    "everyone".into()
}
fn default_currency_name() -> String {
    "Coins".into()
}
fn default_points_per_msg() -> u64 {
    5
}
fn default_msg_cooldown_secs() -> u64 {
    30
}
fn default_sub_multiplier() -> f32 {
    2.0
}
fn default_obs_port() -> u16 {
    4455
}
fn default_reward_color() -> String {
    "#6366F1".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotCommand {
    pub id: String,
    pub trigger: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub response: String,
    #[serde(default = "default_permission")]
    pub permission: String, // "everyone" | "sub" | "vip" | "mod" | "broadcaster"
    #[serde(default = "default_cooldown_global")]
    pub cooldown_global_secs: u64,
    #[serde(default = "default_cooldown_user")]
    pub cooldown_user_secs: u64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub counter: i64,
    #[serde(default)]
    pub uses: u64,
}

fn default_timer_platforms() -> Vec<String> {
    vec!["twitch".into(), "yt-h".into(), "yt-v".into()]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotTimer {
    pub id: String,
    pub name: String,
    pub message: String,
    pub interval_mins: u64,
    pub min_chat_lines: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Platforms this timer is allowed to post to ("twitch", "yt-h", "yt-v")
    #[serde(default = "default_timer_platforms")]
    pub target_platforms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotReward {
    pub id: String,
    pub title: String,
    pub redeem_key: String, // e.g. "skip", "mute", "tts", "hydrate", "scene"
    pub cost: u64,
    #[serde(default)]
    pub prompt: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub is_paused: bool,
    #[serde(default)]
    pub require_input: bool,
    #[serde(default)]
    pub cooldown_secs: u64,
    #[serde(default)]
    pub max_per_stream: u64,
    #[serde(default)]
    pub max_per_user_per_stream: u64,
    #[serde(default = "default_reward_color")]
    pub background_color: String,
    /// Action type: "none" | "skip_song" | "mute_mic" | "tts_alert" | "sound_alert" | "obs_scene"
    pub action_type: String,
    /// Duration in seconds (used by mute_mic and optional obs_scene auto-revert)
    #[serde(default)]
    pub action_duration_secs: u64,
    /// Target value (e.g. OBS scene name, TTS template, or sound preset key)
    #[serde(default)]
    pub action_target: String,
    /// Chat confirmation message
    #[serde(default)]
    pub chat_reply: String,
    /// Linked Twitch Channel Points reward ID when synced to Twitch
    #[serde(default)]
    pub twitch_reward_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoyaltyConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_currency_name")]
    pub currency_name: String,
    #[serde(default = "default_points_per_msg")]
    pub points_per_message: u64,
    #[serde(default = "default_msg_cooldown_secs")]
    pub message_cooldown_secs: u64,
    #[serde(default = "default_sub_multiplier")]
    pub sub_multiplier: f32,
}

impl Default for LoyaltyConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            currency_name: default_currency_name(),
            points_per_message: default_points_per_msg(),
            message_cooldown_secs: default_msg_cooldown_secs(),
            sub_multiplier: default_sub_multiplier(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewerBalance {
    pub username: String,
    pub display_name: String,
    pub platform: String,
    pub points: u64,
    pub messages: u64,
    pub last_seen_iso: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedemptionLogEntry {
    pub id: String,
    pub reward_title: String,
    pub user: String,
    pub platform: String,
    pub source: String, // "loyalty" | "twitch_points" | "test"
    pub cost: u64,
    pub user_input: String,
    pub status: String, // "fulfilled" | "refunded" | "info"
    pub detail: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub auto_reply_twitch: bool,
    #[serde(default = "default_true")]
    pub auto_reply_youtube: bool,
    #[serde(default = "default_true")]
    pub allow_mod_chat_crud: bool,
    #[serde(default = "default_obs_port")]
    pub obs_ws_port: u16,
    #[serde(default)]
    pub auto_backup_folder: String,
    #[serde(default)]
    pub commands: Vec<BotCommand>,
    #[serde(default)]
    pub timers: Vec<BotTimer>,
    #[serde(default)]
    pub rewards: Vec<BotReward>,
    #[serde(default)]
    pub loyalty: LoyaltyConfig,
}

impl Default for BotConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_reply_twitch: true,
            auto_reply_youtube: true,
            allow_mod_chat_crud: true,
            obs_ws_port: default_obs_port(),
            auto_backup_folder: String::new(),
            commands: default_commands(),
            timers: default_timers(),
            rewards: default_rewards(),
            loyalty: LoyaltyConfig::default(),
        }
    }
}

pub fn default_commands() -> Vec<BotCommand> {
    vec![
        BotCommand {
            id: "cmd-discord".into(),
            trigger: "!discord".into(),
            aliases: vec!["!dc".into()],
            response: "Join our community Discord server! (Edit this link in Bot -> Commands)".into(),
            permission: "everyone".into(),
            cooldown_global_secs: 5,
            cooldown_user_secs: 15,
            enabled: true,
            counter: 0,
            uses: 0,
        },
        BotCommand {
            id: "cmd-song".into(),
            trigger: "!song".into(),
            aliases: vec!["!np".into(), "!music".into()],
            response: "Now playing: $(nowplaying)".into(),
            permission: "everyone".into(),
            cooldown_global_secs: 5,
            cooldown_user_secs: 10,
            enabled: true,
            counter: 0,
            uses: 0,
        },
        BotCommand {
            id: "cmd-uptime".into(),
            trigger: "!uptime".into(),
            aliases: vec![],
            response: "Stream session has been active for $(uptime).".into(),
            permission: "everyone".into(),
            cooldown_global_secs: 5,
            cooldown_user_secs: 15,
            enabled: true,
            counter: 0,
            uses: 0,
        },
        BotCommand {
            id: "cmd-lurk".into(),
            trigger: "!lurk".into(),
            aliases: vec![],
            response: "Thanks for lurking, $(user)! Appreciate you hanging out in the stream."
                .into(),
            permission: "everyone".into(),
            cooldown_global_secs: 3,
            cooldown_user_secs: 30,
            enabled: true,
            counter: 0,
            uses: 0,
        },
        BotCommand {
            id: "cmd-deaths".into(),
            trigger: "!deaths".into(),
            aliases: vec!["!death".into()],
            response: "Death counter is now $(count +1)!".into(),
            permission: "mod".into(),
            cooldown_global_secs: 3,
            cooldown_user_secs: 5,
            enabled: true,
            counter: 0,
            uses: 0,
        },
        BotCommand {
            id: "cmd-roll".into(),
            trigger: "!roll".into(),
            aliases: vec!["!dice".into()],
            response: "$(user) rolled a $(random 1 100)!".into(),
            permission: "everyone".into(),
            cooldown_global_secs: 3,
            cooldown_user_secs: 10,
            enabled: true,
            counter: 0,
            uses: 0,
        },
        BotCommand {
            id: "cmd-8ball".into(),
            trigger: "!8ball".into(),
            aliases: vec![],
            response: "$(user), the magic 8-ball says: $(pick Definitely yes!|Ask again later.|No chance!|Outlook looks great!|Better not tell you now.|100% locked in!)".into(),
            permission: "everyone".into(),
            cooldown_global_secs: 3,
            cooldown_user_secs: 10,
            enabled: true,
            counter: 0,
            uses: 0,
        },
        BotCommand {
            id: "cmd-so".into(),
            trigger: "!so".into(),
            aliases: vec!["!shoutout".into()],
            response: "Go check out $(touser) and drop them a follow! https://twitch.tv/$(touser)"
                .into(),
            permission: "mod".into(),
            cooldown_global_secs: 3,
            cooldown_user_secs: 5,
            enabled: true,
            counter: 0,
            uses: 0,
        },
        BotCommand {
            id: "cmd-commands".into(),
            trigger: "!commands".into(),
            aliases: vec!["!help".into()],
            response: "Commands: $(cmdlist) | Points: !points, !top, !redeem <key>".into(),
            permission: "everyone".into(),
            cooldown_global_secs: 10,
            cooldown_user_secs: 20,
            enabled: true,
            counter: 0,
            uses: 0,
        },
    ]
}

pub fn default_timers() -> Vec<BotTimer> {
    vec![
        BotTimer {
            id: "timer-socials".into(),
            name: "Community & Discord Reminder".into(),
            message: "Enjoying the stream? Type !discord to join the community or !commands to see bot commands!".into(),
            interval_mins: 15,
            min_chat_lines: 6,
            enabled: false,
            target_platforms: default_timer_platforms(),
        },
        BotTimer {
            id: "timer-hydrate".into(),
            name: "Hydrate & Stretch".into(),
            message: "Quick reminder to grab some water and check your posture!".into(),
            interval_mins: 30,
            min_chat_lines: 10,
            enabled: false,
            target_platforms: default_timer_platforms(),
        },
    ]
}

pub fn default_rewards() -> Vec<BotReward> {
    vec![
        BotReward {
            id: "rew-skip-song".into(),
            title: "Skip Current Song".into(),
            redeem_key: "skip".into(),
            cost: 500,
            prompt: "Skips the current Spotify or YouTube Music track live!".into(),
            enabled: true,
            is_paused: false,
            require_input: false,
            cooldown_secs: 60,
            max_per_stream: 0,
            max_per_user_per_stream: 0,
            background_color: "#550033".into(),
            action_type: "skip_song".into(),
            action_duration_secs: 0,
            action_target: String::new(),
            chat_reply: "$(user) skipped the current track!".into(),
            twitch_reward_id: None,
        },
        BotReward {
            id: "rew-mute".into(),
            title: "Mute Mic (10s)".into(),
            redeem_key: "mute".into(),
            cost: 500,
            prompt: "Mutes the streamer's microphone for 10 seconds!".into(),
            enabled: true,
            is_paused: false,
            require_input: false,
            cooldown_secs: 120,
            max_per_stream: 0,
            max_per_user_per_stream: 0,
            background_color: "#009988".into(),
            action_type: "mute_mic".into(),
            action_duration_secs: 10,
            action_target: String::new(),
            chat_reply: "$(user) redeemed Mute Mic! Mic is muted for 10 seconds.".into(),
            twitch_reward_id: None,
        },
        BotReward {
            id: "rew-tts".into(),
            title: "TTS Shoutout".into(),
            redeem_key: "tts".into(),
            cost: 300,
            prompt: "Read your message out loud on stream via TTS!".into(),
            enabled: true,
            is_paused: false,
            require_input: true,
            cooldown_secs: 30,
            max_per_stream: 0,
            max_per_user_per_stream: 0,
            background_color: "#FF8800".into(),
            action_type: "tts_alert".into(),
            action_duration_secs: 0,
            action_target: "$(user) says: $(query)".into(),
            chat_reply: "TTS queued for $(user)!".into(),
            twitch_reward_id: None,
        },
        BotReward {
            id: "rew-first".into(),
            title: "1st !".into(),
            redeem_key: "first".into(),
            cost: 300,
            prompt: "Claim first viewer of the stream!".into(),
            enabled: true,
            is_paused: false,
            require_input: false,
            cooldown_secs: 0,
            max_per_stream: 1,
            max_per_user_per_stream: 1,
            background_color: "#772CE8".into(),
            action_type: "sound_alert".into(),
            action_duration_secs: 0,
            action_target: "fanfare".into(),
            chat_reply: "$(user) claimed 1ST in today's stream!".into(),
            twitch_reward_id: None,
        },
        BotReward {
            id: "rew-hydrate".into(),
            title: "Hydrate Check".into(),
            redeem_key: "hydrate".into(),
            cost: 100,
            prompt: "Remind the streamer to drink water!".into(),
            enabled: true,
            is_paused: false,
            require_input: false,
            cooldown_secs: 60,
            max_per_stream: 0,
            max_per_user_per_stream: 0,
            background_color: "#0099FF".into(),
            action_type: "sound_alert".into(),
            action_duration_secs: 0,
            action_target: "chime".into(),
            chat_reply: "$(user) called a Hydrate Check! Drink up!".into(),
            twitch_reward_id: None,
        },
        BotReward {
            id: "rew-obs-scene".into(),
            title: "OBS Facecam Zoom (15s)".into(),
            redeem_key: "scene".into(),
            cost: 750,
            prompt: "Switches OBS to your chosen scene for 15 seconds then auto-reverts!".into(),
            enabled: false,
            is_paused: false,
            require_input: false,
            cooldown_secs: 180,
            max_per_stream: 0,
            max_per_user_per_stream: 0,
            background_color: "#FF3388".into(),
            action_type: "obs_scene".into(),
            action_duration_secs: 15,
            action_target: "Facecam".into(),
            chat_reply: "$(user) switched OBS to Facecam for 15 seconds!".into(),
            twitch_reward_id: None,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotActionRequest {
    pub action_type: String, // "skip_song" | "mute_mic" | "tts_alert" | "sound_alert" | "obs_scene"
    pub duration_secs: u64,
    pub target: String,
    pub tts_text: String,
    pub user: String,
    pub reward_title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotProcessResult {
    pub matched: bool,
    pub reply: Option<String>,
    pub action: Option<BotActionRequest>,
    pub redemption_entry: Option<RedemptionLogEntry>,
    pub config_changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotSnapshot {
    pub config: BotConfig,
    pub top_viewers: Vec<ViewerBalance>,
    pub total_viewers: usize,
    pub recent_redemptions: Vec<RedemptionLogEntry>,
    pub twitch_status: twitch::TwitchAuthStatus,
    pub youtube_status: youtube::YouTubeAuthStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotTtsEvent {
    pub user: String,
    pub text: String,
    pub reward_title: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotSoundEvent {
    pub sound: String, // "chime" | "fanfare" | "hype" | "retro"
    pub user: String,
    pub reward_title: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotActivityEvent {
    pub kind: String, // "reply" | "timer" | "redemption" | "error"
    pub text: String,
    pub platform: String,
    pub timestamp: String,
}

fn bot_config_path() -> PathBuf {
    crate::settings::resolve_config_path("streamer_kit_bot.json")
}

fn bot_loyalty_path() -> PathBuf {
    crate::settings::resolve_config_path("streamer_kit_loyalty.json")
}

fn obs_secret_path() -> PathBuf {
    crate::settings::resolve_config_path("streamer_kit_obs_pw.dat")
}

pub fn save_obs_ws_password(password: &str) -> Result<(), String> {
    let trimmed = password.trim();
    if trimmed.is_empty() {
        let _ = std::fs::remove_file(obs_secret_path());
        return Ok(());
    }
    let enc = crypto::protect_secret(trimmed.as_bytes())?;
    let path = obs_secret_path();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    std::fs::write(&path, enc.as_bytes())
        .map_err(|e| format!("Failed to save encrypted OBS password: {e}"))
}

pub fn load_obs_ws_password() -> Option<String> {
    let raw = std::fs::read_to_string(obs_secret_path()).ok()?;
    let bytes = crypto::unprotect_secret(&raw).ok()?;
    let s = String::from_utf8(bytes).ok()?;
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

fn permission_rank(role: &str) -> u8 {
    match role.trim().to_lowercase().as_str() {
        "broadcaster" | "owner" | "streamer" => 4,
        "mod" | "moderator" => 3,
        "vip" => 2,
        "sub" | "subscriber" | "member" | "founder" => 1,
        _ => 0,
    }
}

fn user_permission_rank(msg: &ChatMessage, streamer_name: &str) -> u8 {
    let mut best = 0u8;
    if !streamer_name.trim().is_empty()
        && msg.author.trim().eq_ignore_ascii_case(streamer_name.trim())
    {
        best = 4;
    }
    for badge in &msg.badges {
        let b = badge.trim().to_lowercase();
        let rank = if b.contains("broadcaster") || b.contains("owner") {
            4
        } else if b.contains("mod") {
            3
        } else if b.contains("vip") {
            2
        } else if b.contains("sub") || b.contains("founder") || b.contains("member") {
            1
        } else {
            0
        };
        if rank > best {
            best = rank;
        }
    }
    best
}

fn normalize_trigger(raw: &str) -> String {
    let t = raw.trim().to_lowercase();
    if t.is_empty() {
        String::new()
    } else if t.starts_with('!') {
        t
    } else {
        format!("!{t}")
    }
}

fn format_uptime(secs: u64) -> String {
    let hrs = secs / 3600;
    let mins = (secs % 3600) / 60;
    let rem = secs % 60;
    if hrs > 0 {
        format!("{hrs}h {mins}m")
    } else if mins > 0 {
        format!("{mins}m {rem}s")
    } else {
        format!("{rem}s")
    }
}

fn simple_pseudo_rand(seed_extra: u64) -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    let seq = BOT_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut x = nanos ^ seed_extra.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seq.wrapping_shl(13);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[derive(Debug, Default)]
struct TimerTracker {
    last_fired: HashMap<String, Instant>,
    lines_since_fire: HashMap<String, u32>,
}

pub struct BotEngine {
    pub config: Arc<Mutex<BotConfig>>,
    pub loyalty: Arc<Mutex<HashMap<String, ViewerBalance>>>,
    pub loyalty_dirty: Arc<AtomicBool>,
    pub redemptions: Arc<Mutex<VecDeque<RedemptionLogEntry>>>,
    pub twitch: Arc<TwitchClient>,
    pub youtube: Arc<YouTubeClient>,
    pub shutdown: Arc<AtomicBool>,
    started_at: Instant,
    cmd_global_cd: Mutex<HashMap<String, Instant>>,
    cmd_user_cd: Mutex<HashMap<(String, String), Instant>>,
    reward_cd: Mutex<HashMap<String, Instant>>,
    loyalty_msg_cd: Mutex<HashMap<String, Instant>>,
    timer_tracker: Mutex<TimerTracker>,
}

impl BotEngine {
    pub fn new() -> Arc<Self> {
        let cfg: BotConfig = std::fs::read_to_string(bot_config_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let balances: HashMap<String, ViewerBalance> = std::fs::read_to_string(bot_loyalty_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        Arc::new(Self {
            config: Arc::new(Mutex::new(cfg)),
            loyalty: Arc::new(Mutex::new(balances)),
            loyalty_dirty: Arc::new(AtomicBool::new(false)),
            redemptions: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_REDEMPTION_LOG))),
            twitch: Arc::new(TwitchClient::new()),
            youtube: Arc::new(YouTubeClient::new()),
            shutdown: Arc::new(AtomicBool::new(false)),
            started_at: Instant::now(),
            cmd_global_cd: Mutex::new(HashMap::new()),
            cmd_user_cd: Mutex::new(HashMap::new()),
            reward_cd: Mutex::new(HashMap::new()),
            loyalty_msg_cd: Mutex::new(HashMap::new()),
            timer_tracker: Mutex::new(TimerTracker::default()),
        })
    }

    pub fn stop_all(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.twitch.stop_eventsub();
        self.flush_loyalty_now();
    }

    pub fn save_config(&self) -> Result<(), String> {
        let cfg = self.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
        crate::settings::atomic_write_json(&bot_config_path(), &cfg)
    }

    pub fn get_config(&self) -> BotConfig {
        self.config.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn update_config(&self, mut next: BotConfig) -> Result<BotConfig, String> {
        // Normalize triggers & keys so duplicates/missing bangs can't break matching
        for cmd in &mut next.commands {
            cmd.trigger = normalize_trigger(&cmd.trigger);
            cmd.aliases = cmd
                .aliases
                .iter()
                .map(|a| normalize_trigger(a))
                .filter(|a| !a.is_empty() && a != &cmd.trigger)
                .collect();
            cmd.cooldown_global_secs = cmd.cooldown_global_secs.min(3600);
            cmd.cooldown_user_secs = cmd.cooldown_user_secs.min(3600);
        }
        next.commands.retain(|c| !c.trigger.is_empty());

        for t in &mut next.timers {
            t.interval_mins = t.interval_mins.clamp(1, 240);
            t.min_chat_lines = t.min_chat_lines.min(500);
        }

        for r in &mut next.rewards {
            r.redeem_key = r
                .redeem_key
                .trim()
                .to_lowercase()
                .trim_start_matches('!')
                .to_string();
            r.cost = r.cost.max(1);
            r.cooldown_secs = r.cooldown_secs.min(86400);
            r.action_duration_secs = r.action_duration_secs.min(300);
        }
        next.loyalty.points_per_message = next.loyalty.points_per_message.clamp(1, 10_000);
        next.loyalty.message_cooldown_secs = next.loyalty.message_cooldown_secs.clamp(5, 600);
        next.loyalty.sub_multiplier = next.loyalty.sub_multiplier.clamp(1.0, 10.0);
        if next.loyalty.currency_name.trim().is_empty() {
            next.loyalty.currency_name = default_currency_name();
        }
        if next.obs_ws_port == 0 {
            next.obs_ws_port = default_obs_port();
        }

        {
            let mut g = self.config.lock().unwrap_or_else(|e| e.into_inner());
            *g = next.clone();
        }
        self.save_config()?;
        Ok(next)
    }

    pub fn snapshot(&self) -> BotSnapshot {
        let cfg = self.get_config();
        let (top_viewers, total_viewers) = {
            let map = self.loyalty.lock().unwrap_or_else(|e| e.into_inner());
            let mut list: Vec<ViewerBalance> = map.values().cloned().collect();
            list.sort_by(|a, b| b.points.cmp(&a.points).then_with(|| a.username.cmp(&b.username)));
            let total = list.len();
            list.truncate(25);
            (list, total)
        };
        let recent_redemptions: Vec<RedemptionLogEntry> = self
            .redemptions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect();

        BotSnapshot {
            config: cfg,
            top_viewers,
            total_viewers,
            recent_redemptions,
            twitch_status: self.twitch.status(),
            youtube_status: self.youtube.status(),
        }
    }

    pub fn export_loyalty_map(&self) -> HashMap<String, ViewerBalance> {
        self.loyalty.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn import_loyalty_map(&self, mut map: HashMap<String, ViewerBalance>) {
        if map.len() > MAX_LOYALTY_VIEWERS {
            let mut entries: Vec<(String, ViewerBalance)> = map.into_iter().collect();
            entries.sort_by(|a, b| b.1.points.cmp(&a.1.points));
            entries.truncate(MAX_LOYALTY_VIEWERS);
            map = entries.into_iter().collect();
        }
        {
            let mut g = self.loyalty.lock().unwrap_or_else(|e| e.into_inner());
            *g = map;
        }
        self.loyalty_dirty.store(true, Ordering::SeqCst);
        self.flush_loyalty_now();
    }

    pub fn flush_loyalty_if_dirty(&self) {
        if self.loyalty_dirty.swap(false, Ordering::SeqCst) {
            let map = self.loyalty.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Err(e) = crate::settings::atomic_write_json(&bot_loyalty_path(), &map) {
                eprintln!("[StreamerKit] Failed to flush loyalty balances: {e}");
                self.loyalty_dirty.store(true, Ordering::SeqCst);
            }
        }
    }

    pub fn flush_loyalty_now(&self) {
        let map = self.loyalty.lock().unwrap_or_else(|e| e.into_inner()).clone();
        self.loyalty_dirty.store(false, Ordering::SeqCst);
        if let Err(e) = crate::settings::atomic_write_json(&bot_loyalty_path(), &map) {
            eprintln!("[StreamerKit] Failed to save loyalty balances: {e}");
        }
    }

    pub fn adjust_viewer_points(
        &self,
        username: &str,
        delta: i64,
        platform: &str,
    ) -> Result<ViewerBalance, String> {
        let key = username.trim().to_lowercase();
        if key.is_empty() {
            return Err("Username cannot be empty.".into());
        }
        let now_iso = Utc::now().to_rfc3339();
        let updated = {
            let mut map = self.loyalty.lock().unwrap_or_else(|e| e.into_inner());
            let entry = map.entry(key.clone()).or_insert_with(|| ViewerBalance {
                username: key.clone(),
                display_name: username.trim().to_string(),
                platform: if platform.trim().is_empty() {
                    "twitch".into()
                } else {
                    platform.trim().to_string()
                },
                points: 0,
                messages: 0,
                last_seen_iso: now_iso.clone(),
            });
            if delta >= 0 {
                entry.points = entry.points.saturating_add(delta as u64);
            } else {
                entry.points = entry.points.saturating_sub(delta.unsigned_abs());
            }
            entry.last_seen_iso = now_iso;
            entry.clone()
        };
        self.loyalty_dirty.store(true, Ordering::SeqCst);
        Ok(updated)
    }

    pub fn reset_counters(&self) -> Result<BotConfig, String> {
        let updated = {
            let mut g = self.config.lock().unwrap_or_else(|e| e.into_inner());
            for cmd in &mut g.commands {
                cmd.counter = 0;
                cmd.uses = 0;
            }
            g.clone()
        };
        self.save_config()?;
        Ok(updated)
    }

    pub fn record_redemption(&self, entry: RedemptionLogEntry) {
        let mut q = self.redemptions.lock().unwrap_or_else(|e| e.into_inner());
        q.push_front(entry);
        while q.len() > MAX_REDEMPTION_LOG {
            q.pop_back();
        }
    }

    pub fn update_redemption_log_status(&self, id: &str, status: &str, detail: &str) {
        let mut q = self.redemptions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(item) = q.iter_mut().find(|r| r.id == id) {
            item.status = status.to_string();
            item.detail = detail.to_string();
        }
    }

    pub fn link_twitch_reward_id(&self, local_reward_id: &str, twitch_id: Option<String>) {
        let changed = {
            let mut g = self.config.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(r) = g.rewards.iter_mut().find(|r| r.id == local_reward_id) {
                r.twitch_reward_id = twitch_id;
                true
            } else {
                false
            }
        };
        if changed {
            let _ = self.save_config();
        }
    }

    /// Imports existing Twitch Channel Points rewards into Streamer Kit without duplicating.
    /// Returns the number of newly added or updated reward tiles.
    pub fn import_twitch_rewards(&self, remote_rewards: Vec<TwitchCustomReward>) -> usize {
        let mut touched = 0usize;
        {
            let mut g = self.config.lock().unwrap_or_else(|e| e.into_inner());
            for remote in remote_rewards {
                if let Some(existing) = g.rewards.iter_mut().find(|r| {
                    r.twitch_reward_id.as_deref() == Some(remote.id.as_str())
                        || r.title.eq_ignore_ascii_case(remote.title.trim())
                }) {
                    existing.twitch_reward_id = Some(remote.id);
                    existing.title = remote.title;
                    existing.cost = remote.cost.max(1);
                    existing.prompt = remote.prompt;
                    existing.enabled = remote.is_enabled;
                    existing.is_paused = remote.is_paused;
                    existing.require_input = remote.is_user_input_required;
                    existing.background_color = remote.background_color;
                    existing.cooldown_secs = remote.global_cooldown_seconds;
                    existing.max_per_stream = remote.max_per_stream;
                    existing.max_per_user_per_stream = remote.max_per_user_per_stream;
                    touched += 1;
                } else {
                    let slug: String = remote
                        .title
                        .to_lowercase()
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric())
                        .take(16)
                        .collect();
                    let redeem_key = if slug.is_empty() {
                        next_id("tw")
                    } else {
                        slug
                    };
                    g.rewards.push(BotReward {
                        id: next_id("rew"),
                        title: remote.title.clone(),
                        redeem_key,
                        cost: remote.cost.max(1),
                        prompt: remote.prompt,
                        enabled: remote.is_enabled,
                        is_paused: remote.is_paused,
                        require_input: remote.is_user_input_required,
                        cooldown_secs: remote.global_cooldown_seconds,
                        max_per_stream: remote.max_per_stream,
                        max_per_user_per_stream: remote.max_per_user_per_stream,
                        background_color: remote.background_color,
                        action_type: "none".into(),
                        action_duration_secs: 0,
                        action_target: String::new(),
                        chat_reply: format!("$(user) redeemed {}!", remote.title),
                        twitch_reward_id: Some(remote.id),
                    });
                    touched += 1;
                }
            }
        }
        if touched > 0 {
            let _ = self.save_config();
        }
        touched
    }

    fn award_loyalty_for_message(&self, msg: &ChatMessage, rank: u8, cfg: &LoyaltyConfig) -> u64 {
        let key = msg.author.trim().to_lowercase();
        if key.is_empty() {
            return 0;
        }
        let now = Instant::now();
        let allow_earn = {
            let mut cd = self.loyalty_msg_cd.lock().unwrap_or_else(|e| e.into_inner());
            if cd.len() > 20_000 {
                let cutoff = Duration::from_secs(cfg.message_cooldown_secs.max(60));
                cd.retain(|_, ts| now.duration_since(*ts) < cutoff);
            }
            match cd.get(&key) {
                Some(&last) if now.duration_since(last) < Duration::from_secs(cfg.message_cooldown_secs) => {
                    false
                }
                _ => {
                    cd.insert(key.clone(), now);
                    true
                }
            }
        };

        let earned = if cfg.enabled && allow_earn {
            let mult = if rank >= 1 { cfg.sub_multiplier } else { 1.0 };
            ((cfg.points_per_message as f32) * mult).round().max(1.0) as u64
        } else {
            0
        };

        let mut map = self.loyalty.lock().unwrap_or_else(|e| e.into_inner());
        if !map.contains_key(&key) && map.len() >= MAX_LOYALTY_VIEWERS {
            return 0;
        }
        let entry = map.entry(key.clone()).or_insert_with(|| ViewerBalance {
            username: key,
            display_name: msg.author.trim().to_string(),
            platform: msg.platform.clone(),
            points: 0,
            messages: 0,
            last_seen_iso: Utc::now().to_rfc3339(),
        });
        entry.display_name = msg.author.trim().to_string();
        entry.platform = msg.platform.clone();
        entry.messages = entry.messages.saturating_add(1);
        entry.points = entry.points.saturating_add(earned);
        entry.last_seen_iso = Utc::now().to_rfc3339();
        let balance = entry.points;
        drop(map);

        if earned > 0 {
            self.loyalty_dirty.store(true, Ordering::SeqCst);
        }
        balance
    }

    fn get_viewer_points(&self, username: &str) -> u64 {
        let key = username.trim().to_lowercase();
        self.loyalty
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .map(|v| v.points)
            .unwrap_or(0)
    }

    fn bump_timer_chat_lines(&self) {
        let timer_ids: Vec<String> = self
            .config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .timers
            .iter()
            .filter(|t| t.enabled)
            .map(|t| t.id.clone())
            .collect();
        let mut tr = self.timer_tracker.lock().unwrap_or_else(|e| e.into_inner());
        for id in timer_ids {
            let count = tr.lines_since_fire.entry(id).or_insert(0);
            *count = count.saturating_add(1);
        }
    }

    /// Checks if any enabled smart timer has passed both `interval_mins` and `min_chat_lines`.
    /// Returns `(rendered_message, target_platforms)` so callers strictly isolate platform delivery.
    pub fn poll_due_timer(&self, now_playing: &NowPlayingInfo) -> Option<(String, Vec<String>)> {
        let cfg = self.get_config();
        if !cfg.enabled {
            return None;
        }
        let now = Instant::now();
        let mut tr = self.timer_tracker.lock().unwrap_or_else(|e| e.into_inner());
        for timer in &cfg.timers {
            if !timer.enabled || timer.message.trim().is_empty() {
                continue;
            }
            let lines = *tr.lines_since_fire.get(&timer.id).unwrap_or(&0);
            let last = tr
                .last_fired
                .entry(timer.id.clone())
                .or_insert(self.started_at);
            if now.duration_since(*last) >= Duration::from_secs(timer.interval_mins.max(1) * 60)
                && lines >= timer.min_chat_lines
            {
                *last = now;
                tr.lines_since_fire.insert(timer.id.clone(), 0);
                let mut dummy_counter = 0i64;
                let rendered = evaluate_template(
                    &timer.message,
                    "Chat",
                    &[],
                    "multi",
                    now_playing,
                    self.started_at.elapsed().as_secs(),
                    0,
                    &cfg.loyalty.currency_name,
                    &enabled_cmd_list(&cfg),
                    &mut dummy_counter,
                );
                let targets = if timer.target_platforms.is_empty() {
                    default_timer_platforms()
                } else {
                    timer.target_platforms.clone()
                };
                return Some((rendered, targets));
            }
        }
        None
    }

    /// Processes an incoming chat message: awards loyalty points, checks built-in & custom commands,
    /// and returns any chat reply or local reward action to execute.
    pub fn handle_chat_message(
        &self,
        msg: &ChatMessage,
        now_playing: &NowPlayingInfo,
        streamer_name: &str,
    ) -> BotProcessResult {
        let cfg_snapshot = self.get_config();
        if !cfg_snapshot.enabled {
            return BotProcessResult {
                matched: false,
                reply: None,
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        }

        let rank = user_permission_rank(msg, streamer_name);
        let viewer_points = self.award_loyalty_for_message(msg, rank, &cfg_snapshot.loyalty);
        self.bump_timer_chat_lines();

        let text = msg.text.trim();
        if !text.starts_with('!') {
            return BotProcessResult {
                matched: false,
                reply: None,
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        }

        let mut parts = text.split_whitespace();
        let raw_cmd = parts.next().unwrap_or("").to_lowercase();
        let args: Vec<&str> = parts.collect();

        // 1. Built-in Mod/Broadcaster Chat CRUD: !addcom / !editcom / !delcom
        if cfg_snapshot.allow_mod_chat_crud
            && matches!(raw_cmd.as_str(), "!addcom" | "!editcom" | "!delcom")
        {
            if rank < 3 {
                return BotProcessResult {
                    matched: true,
                    reply: Some(format!(
                        "@{}, only Moderators or the Broadcaster can manage commands.",
                        msg.author
                    )),
                    action: None,
                    redemption_entry: None,
                    config_changed: false,
                };
            }
            return self.handle_chat_crud(&raw_cmd, &args, &msg.author);
        }

        // 2. Built-in Loyalty Commands: !points / !coins / !top / !redeem
        let currency_trigger = format!("!{}", cfg_snapshot.loyalty.currency_name.to_lowercase());
        if raw_cmd == "!points" || raw_cmd == "!balance" || raw_cmd == currency_trigger {
            let target = args
                .first()
                .map(|s| s.trim_start_matches('@'))
                .filter(|s| !s.is_empty());
            let (who, pts) = if let Some(t) = target {
                (t.to_string(), self.get_viewer_points(t))
            } else {
                (msg.author.clone(), viewer_points)
            };
            return BotProcessResult {
                matched: true,
                reply: Some(format!(
                    "{who} has {pts} {}.",
                    cfg_snapshot.loyalty.currency_name
                )),
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        }

        if raw_cmd == "!top" || raw_cmd == "!leaderboard" {
            let map = self.loyalty.lock().unwrap_or_else(|e| e.into_inner());
            let mut list: Vec<&ViewerBalance> = map.values().collect();
            list.sort_by(|a, b| b.points.cmp(&a.points));
            let top5: Vec<String> = list
                .into_iter()
                .take(5)
                .enumerate()
                .map(|(idx, v)| format!("{}. {} ({})", idx + 1, v.display_name, v.points))
                .collect();
            let reply = if top5.is_empty() {
                format!(
                    "No {} earned yet — chat to start earning!",
                    cfg_snapshot.loyalty.currency_name
                )
            } else {
                format!(
                    "Top {} Leaderboard: {}",
                    cfg_snapshot.loyalty.currency_name,
                    top5.join(" | ")
                )
            };
            return BotProcessResult {
                matched: true,
                reply: Some(reply),
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        }

        if raw_cmd == "!redeem" {
            return self.handle_loyalty_redeem(msg, &args, now_playing, &cfg_snapshot);
        }

        // 3. Custom Commands (with aliases, permissions, global + user cooldowns, counters & variables)
        let now = Instant::now();
        let mut matched_idx: Option<usize> = None;
        for (i, c) in cfg_snapshot.commands.iter().enumerate() {
            if !c.enabled {
                continue;
            }
            if c.trigger.eq_ignore_ascii_case(&raw_cmd)
                || c.aliases.iter().any(|a| a.eq_ignore_ascii_case(&raw_cmd))
            {
                matched_idx = Some(i);
                break;
            }
        }

        let Some(cmd_idx) = matched_idx else {
            return BotProcessResult {
                matched: false,
                reply: None,
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        };

        let cmd = &cfg_snapshot.commands[cmd_idx];
        let req_rank = permission_rank(&cmd.permission);
        if rank < req_rank {
            return BotProcessResult {
                matched: true,
                reply: None,
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        }

        // Cooldown checks (Broadcaster bypasses cooldowns)
        if rank < 4 {
            let mut gcd = self.cmd_global_cd.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(&last) = gcd.get(&cmd.id) {
                if now.duration_since(last) < Duration::from_secs(cmd.cooldown_global_secs) {
                    return BotProcessResult {
                        matched: true,
                        reply: None,
                        action: None,
                        redemption_entry: None,
                        config_changed: false,
                    };
                }
            }
            let ukey = (cmd.id.clone(), msg.author.to_lowercase());
            let mut ucd = self.cmd_user_cd.lock().unwrap_or_else(|e| e.into_inner());
            if ucd.len() > 10_000 {
                ucd.retain(|_, ts| now.duration_since(*ts) < Duration::from_secs(300));
            }
            if let Some(&last_u) = ucd.get(&ukey) {
                if now.duration_since(last_u) < Duration::from_secs(cmd.cooldown_user_secs) {
                    return BotProcessResult {
                        matched: true,
                        reply: None,
                        action: None,
                        redemption_entry: None,
                        config_changed: false,
                    };
                }
            }
            gcd.insert(cmd.id.clone(), now);
            ucd.insert(ukey, now);
        }

        let mut counter_val = cmd.counter;
        let rendered = evaluate_template(
            &cmd.response,
            &msg.author,
            &args,
            &msg.platform,
            now_playing,
            self.started_at.elapsed().as_secs(),
            viewer_points,
            &cfg_snapshot.loyalty.currency_name,
            &enabled_cmd_list(&cfg_snapshot),
            &mut counter_val,
        );

        let mut config_changed = false;
        {
            let mut g = self.config.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(c) = g.commands.iter_mut().find(|c| c.id == cmd.id) {
                c.uses = c.uses.saturating_add(1);
                if c.counter != counter_val {
                    c.counter = counter_val;
                    config_changed = true;
                }
            }
        }
        if config_changed {
            let _ = self.save_config();
        }

        BotProcessResult {
            matched: true,
            reply: Some(rendered),
            action: None,
            redemption_entry: None,
            config_changed,
        }
    }

    fn handle_chat_crud(&self, cmd: &str, args: &[&str], author: &str) -> BotProcessResult {
        if cmd == "!delcom" {
            let Some(raw_t) = args.first() else {
                return BotProcessResult {
                    matched: true,
                    reply: Some("Usage: !delcom <!trigger>".into()),
                    action: None,
                    redemption_entry: None,
                    config_changed: false,
                };
            };
            let trig = normalize_trigger(raw_t);
            let removed = {
                let mut g = self.config.lock().unwrap_or_else(|e| e.into_inner());
                let before = g.commands.len();
                g.commands.retain(|c| !c.trigger.eq_ignore_ascii_case(&trig));
                g.commands.len() < before
            };
            if removed {
                let _ = self.save_config();
                return BotProcessResult {
                    matched: true,
                    reply: Some(format!("@{author}, removed command {trig}.")),
                    action: None,
                    redemption_entry: None,
                    config_changed: true,
                };
            }
            return BotProcessResult {
                matched: true,
                reply: Some(format!("@{author}, command {trig} was not found.")),
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        }

        if args.len() < 2 {
            return BotProcessResult {
                matched: true,
                reply: Some(format!("Usage: {cmd} <!trigger> <response text>")),
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        }

        let trig = normalize_trigger(args[0]);
        if trig.len() < 2 || trig.len() > 32 {
            return BotProcessResult {
                matched: true,
                reply: Some("Command trigger must be 2-32 characters.".into()),
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        }
        let response = args[1..].join(" ");
        let mut g = self.config.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = g
            .commands
            .iter_mut()
            .find(|c| c.trigger.eq_ignore_ascii_case(&trig))
        {
            if cmd == "!addcom" {
                return BotProcessResult {
                    matched: true,
                    reply: Some(format!(
                        "@{author}, {trig} already exists. Use !editcom {trig} <new response>."
                    )),
                    action: None,
                    redemption_entry: None,
                    config_changed: false,
                };
            }
            existing.response = response;
            drop(g);
            let _ = self.save_config();
            return BotProcessResult {
                matched: true,
                reply: Some(format!("@{author}, updated command {trig}!")),
                action: None,
                redemption_entry: None,
                config_changed: true,
            };
        }

        if cmd == "!editcom" {
            return BotProcessResult {
                matched: true,
                reply: Some(format!(
                    "@{author}, {trig} does not exist yet. Use !addcom {trig} <response>."
                )),
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        }

        g.commands.push(BotCommand {
            id: next_id("cmd"),
            trigger: trig.clone(),
            aliases: Vec::new(),
            response,
            permission: "everyone".into(),
            cooldown_global_secs: 5,
            cooldown_user_secs: 15,
            enabled: true,
            counter: 0,
            uses: 0,
        });
        drop(g);
        let _ = self.save_config();
        BotProcessResult {
            matched: true,
            reply: Some(format!("@{author}, added command {trig}!")),
            action: None,
            redemption_entry: None,
            config_changed: true,
        }
    }

    fn handle_loyalty_redeem(
        &self,
        msg: &ChatMessage,
        args: &[&str],
        now_playing: &NowPlayingInfo,
        cfg: &BotConfig,
    ) -> BotProcessResult {
        if args.is_empty() {
            let list: Vec<String> = cfg
                .rewards
                .iter()
                .filter(|r| r.enabled && !r.is_paused)
                .map(|r| format!("{} ({} {})", r.redeem_key, r.cost, cfg.loyalty.currency_name))
                .collect();
            let reply = if list.is_empty() {
                "No rewards are currently active.".into()
            } else {
                format!("Available !redeem rewards: {}", list.join(" | "))
            };
            return BotProcessResult {
                matched: true,
                reply: Some(reply),
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        }

        let key_req = args[0].trim().to_lowercase();
        let Some(reward) = cfg
            .rewards
            .iter()
            .find(|r| r.enabled && !r.is_paused && r.redeem_key.eq_ignore_ascii_case(&key_req))
        else {
            return BotProcessResult {
                matched: true,
                reply: Some(format!(
                    "@{}, unknown reward '{}'. Type !redeem to see available rewards.",
                    msg.author, args[0]
                )),
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        };

        let user_input = if args.len() > 1 {
            args[1..].join(" ")
        } else {
            String::new()
        };
        if reward.require_input && user_input.trim().is_empty() {
            return BotProcessResult {
                matched: true,
                reply: Some(format!(
                    "@{}, please include a message: !redeem {} <your message>",
                    msg.author, reward.redeem_key
                )),
                action: None,
                redemption_entry: None,
                config_changed: false,
            };
        }

        // Check reward cooldown
        let now = Instant::now();
        {
            let mut rcd = self.reward_cd.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(&last) = rcd.get(&reward.id) {
                let elapsed = now.duration_since(last).as_secs();
                if elapsed < reward.cooldown_secs {
                    let wait = reward.cooldown_secs - elapsed;
                    return BotProcessResult {
                        matched: true,
                        reply: Some(format!(
                            "@{}, '{}' is on cooldown ({wait}s left).",
                            msg.author, reward.title
                        )),
                        action: None,
                        redemption_entry: None,
                        config_changed: false,
                    };
                }
            }
        }

        // Deduct local loyalty points atomically
        let user_key = msg.author.trim().to_lowercase();
        let deducted = {
            let mut map = self.loyalty.lock().unwrap_or_else(|e| e.into_inner());
            let entry = map.entry(user_key.clone()).or_insert_with(|| ViewerBalance {
                username: user_key,
                display_name: msg.author.clone(),
                platform: msg.platform.clone(),
                points: 0,
                messages: 0,
                last_seen_iso: Utc::now().to_rfc3339(),
            });
            if entry.points < reward.cost {
                Err(entry.points)
            } else {
                entry.points -= reward.cost;
                Ok(entry.points)
            }
        };

        let remaining = match deducted {
            Ok(rem) => {
                self.loyalty_dirty.store(true, Ordering::SeqCst);
                // Only start the cooldown once the redemption actually succeeds.
                self.reward_cd
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(reward.id.clone(), now);
                rem
            }
            Err(have) => {
                return BotProcessResult {
                    matched: true,
                    reply: Some(format!(
                        "@{}, you need {} {} for '{}' (you have {have}).",
                        msg.author, reward.cost, cfg.loyalty.currency_name, reward.title
                    )),
                    action: None,
                    redemption_entry: None,
                    config_changed: false,
                };
            }
        };

        self.build_reward_execution(
            reward,
            &msg.author,
            &msg.platform,
            "loyalty",
            &user_input,
            remaining,
            now_playing,
            cfg,
        )
    }

    /// Handles a real-time Twitch EventSub Channel Point redemption.
    pub fn handle_twitch_redemption(
        &self,
        ev: &TwitchRedemptionEvent,
        now_playing: &NowPlayingInfo,
    ) -> BotProcessResult {
        let cfg = self.get_config();
        let reward = cfg.rewards.iter().find(|r| {
            r.enabled
                && (r.twitch_reward_id.as_deref() == Some(ev.reward_id.as_str())
                    || r.title.eq_ignore_ascii_case(ev.reward_title.trim()))
        });

        let Some(matched) = reward else {
            let log = RedemptionLogEntry {
                id: if ev.redemption_id.is_empty() {
                    next_id("red")
                } else {
                    ev.redemption_id.clone()
                },
                reward_title: ev.reward_title.clone(),
                user: ev.user_name.clone(),
                platform: "twitch".into(),
                source: "twitch_points".into(),
                cost: ev.reward_cost,
                user_input: ev.user_input.clone(),
                status: "info".into(),
                detail: "Unmapped Twitch Channel Point reward (no local action linked)".into(),
                timestamp: Utc::now().to_rfc3339(),
            };
            self.record_redemption(log.clone());
            return BotProcessResult {
                matched: false,
                reply: None,
                action: None,
                redemption_entry: Some(log),
                config_changed: false,
            };
        };

        self.build_reward_execution(
            matched,
            &ev.user_name,
            "twitch",
            "twitch_points",
            &ev.user_input,
            self.get_viewer_points(&ev.user_name),
            now_playing,
            &cfg,
        )
    }

    pub fn trigger_reward_test(
        &self,
        reward_id: &str,
        test_user: &str,
        test_input: &str,
        now_playing: &NowPlayingInfo,
    ) -> Result<BotProcessResult, String> {
        let cfg = self.get_config();
        let reward = cfg
            .rewards
            .iter()
            .find(|r| r.id == reward_id)
            .ok_or("Reward not found.")?;
        let user = if test_user.trim().is_empty() {
            "TestViewer"
        } else {
            test_user.trim()
        };
        Ok(self.build_reward_execution(
            reward,
            user,
            "twitch",
            "test",
            test_input,
            1000,
            now_playing,
            &cfg,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn build_reward_execution(
        &self,
        reward: &BotReward,
        user: &str,
        platform: &str,
        source: &str,
        user_input: &str,
        viewer_points: u64,
        now_playing: &NowPlayingInfo,
        cfg: &BotConfig,
    ) -> BotProcessResult {
        let input_args: Vec<&str> = user_input.split_whitespace().collect();
        let mut dummy_c = 0i64;
        let reply_template = if reward.chat_reply.trim().is_empty() {
            format!("$(user) redeemed {}!", reward.title)
        } else {
            reward.chat_reply.clone()
        };
        let reply = evaluate_template(
            &reply_template,
            user,
            &input_args,
            platform,
            now_playing,
            self.started_at.elapsed().as_secs(),
            viewer_points,
            &cfg.loyalty.currency_name,
            &enabled_cmd_list(cfg),
            &mut dummy_c,
        );

        let action = if reward.action_type != "none" && !reward.action_type.is_empty() {
            let tts_text = if reward.action_type == "tts_alert" {
                let tpl = if reward.action_target.trim().is_empty() {
                    "$(user) redeemed $(query)"
                } else {
                    reward.action_target.as_str()
                };
                evaluate_template(
                    tpl,
                    user,
                    &input_args,
                    platform,
                    now_playing,
                    self.started_at.elapsed().as_secs(),
                    viewer_points,
                    &cfg.loyalty.currency_name,
                    &enabled_cmd_list(cfg),
                    &mut dummy_c,
                )
            } else {
                String::new()
            };
            Some(BotActionRequest {
                action_type: reward.action_type.clone(),
                duration_secs: reward.action_duration_secs,
                target: reward.action_target.clone(),
                tts_text,
                user: user.to_string(),
                reward_title: reward.title.clone(),
            })
        } else {
            None
        };

        let entry = RedemptionLogEntry {
            id: next_id("red"),
            reward_title: reward.title.clone(),
            user: user.to_string(),
            platform: platform.to_string(),
            source: source.to_string(),
            cost: reward.cost,
            user_input: user_input.to_string(),
            status: "fulfilled".into(),
            detail: if let Some(ref a) = action {
                format!("Triggered {}", a.action_type)
            } else {
                "Chat reply sent".into()
            },
            timestamp: Utc::now().to_rfc3339(),
        };
        self.record_redemption(entry.clone());

        BotProcessResult {
            matched: true,
            reply: Some(reply),
            action,
            redemption_entry: Some(entry),
            config_changed: false,
        }
    }
}

fn enabled_cmd_list(cfg: &BotConfig) -> String {
    let items: Vec<&str> = cfg
        .commands
        .iter()
        .filter(|c| c.enabled)
        .map(|c| c.trigger.as_str())
        .collect();
    if items.is_empty() {
        "None".into()
    } else {
        items.join(", ")
    }
}

/// Evaluates Nightbot / StreamElements-style template variables cleanly without regex bloat.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_template(
    template: &str,
    user: &str,
    args: &[&str],
    platform: &str,
    now_playing: &NowPlayingInfo,
    uptime_secs: u64,
    viewer_points: u64,
    currency_name: &str,
    cmd_list: &str,
    counter: &mut i64,
) -> String {
    let query = args.join(" ");
    let touser = args
        .first()
        .map(|s| s.trim_start_matches('@'))
        .filter(|s| !s.is_empty())
        .unwrap_or(user);
    let now_playing_str = if now_playing.title.trim().is_empty()
        || now_playing.title.eq_ignore_ascii_case("Nothing Playing")
    {
        "Nothing playing right now".to_string()
    } else if now_playing.artist.trim().is_empty() {
        now_playing.title.clone()
    } else {
        format!("{} - {}", now_playing.title, now_playing.artist)
    };

    let mut out = String::with_capacity(template.len() + 32);
    let bytes = template.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1] == b'(' {
            if let Some(rel_end) = template[i + 2..].find(')') {
                let expr = template[i + 2..i + 2 + rel_end].trim();
                let replacement = resolve_variable(
                    expr,
                    user,
                    touser,
                    args,
                    &query,
                    platform,
                    now_playing,
                    &now_playing_str,
                    uptime_secs,
                    viewer_points,
                    currency_name,
                    cmd_list,
                    counter,
                );
                out.push_str(&replacement);
                i = i + 2 + rel_end + 1;
                continue;
            }
        }
        let ch = template[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn resolve_variable(
    expr: &str,
    user: &str,
    touser: &str,
    args: &[&str],
    query: &str,
    platform: &str,
    now_playing: &NowPlayingInfo,
    now_playing_str: &str,
    uptime_secs: u64,
    viewer_points: u64,
    currency_name: &str,
    cmd_list: &str,
    counter: &mut i64,
) -> String {
    let lower = expr.to_lowercase();
    match lower.as_str() {
        "user" | "sender" => user.to_string(),
        "touser" | "target" => touser.to_string(),
        "query" | "args" => query.to_string(),
        "1" => args.first().copied().unwrap_or("").to_string(),
        "2" => args.get(1).copied().unwrap_or("").to_string(),
        "3" => args.get(2).copied().unwrap_or("").to_string(),
        "song" | "track" => now_playing.title.clone(),
        "artist" => now_playing.artist.clone(),
        "nowplaying" | "np" => now_playing_str.to_string(),
        "platform" => platform.to_string(),
        "uptime" => format_uptime(uptime_secs),
        "points" | "balance" => viewer_points.to_string(),
        "currency" => currency_name.to_string(),
        "cmdlist" => cmd_list.to_string(),
        "count" => counter.to_string(),
        _ if lower.starts_with("count ") => {
            let op = expr[6..].trim();
            if op.eq_ignore_ascii_case("reset") {
                *counter = 0;
            } else if let Ok(delta) = op.parse::<i64>() {
                *counter = counter.saturating_add(delta);
            }
            counter.to_string()
        }
        _ if lower.starts_with("random ") => {
            let nums: Vec<i64> = expr[7..]
                .split_whitespace()
                .filter_map(|t| t.parse::<i64>().ok())
                .collect();
            let (lo, hi) = if nums.len() >= 2 {
                (nums[0].min(nums[1]), nums[0].max(nums[1]))
            } else if nums.len() == 1 {
                (1, nums[0].max(1))
            } else {
                (1, 100)
            };
            let span = (hi - lo).unsigned_abs().saturating_add(1);
            let picked = lo + (simple_pseudo_rand(span) % span) as i64;
            picked.to_string()
        }
        _ if lower.starts_with("pick ") => {
            let choices: Vec<&str> = expr[5..]
                .split('|')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            if choices.is_empty() {
                String::new()
            } else {
                let idx = (simple_pseudo_rand(choices.len() as u64) as usize) % choices.len();
                choices[idx].to_string()
            }
        }
        _ => format!("$({expr})"),
    }
}

/// Versioned full-app JSON backup snapshot (strictly excludes OAuth tokens and OBS passwords!).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullBackupBundle {
    pub schema_version: u32,
    pub exported_at: String,
    pub app_version: String,
    pub app_settings: crate::settings::AppGlobalSettings,
    pub mic_profile: crate::mic::PersistedMicProfile,
    pub router_config: crate::router::RouterPersistedConfig,
    pub chat_config: crate::chat::ChatConfig,
    pub media_config: crate::media::MediaConfig,
    pub bot_config: BotConfig,
    #[serde(default)]
    pub loyalty_balances: HashMap<String, ViewerBalance>,
}

pub fn parse_backup_json(raw_json: &str) -> Result<FullBackupBundle, String> {
    if raw_json.len() > MAX_BACKUP_BYTES {
        return Err("Backup file exceeds the 8 MB safety limit.".into());
    }
    let bundle: FullBackupBundle = serde_json::from_str(raw_json)
        .map_err(|e| format!("Invalid Streamer Kit backup JSON: {e}"))?;
    if bundle.schema_version == 0 || bundle.schema_version > 5 {
        return Err(format!(
            "Unsupported backup schema version {}.",
            bundle.schema_version
        ));
    }
    Ok(bundle)
}

/// Atomically writes `streamer-kit-backup.json` into a user-selected local/Google Drive/OneDrive folder.
pub fn write_backup_to_folder(folder_path: &str, bundle: &FullBackupBundle) -> Result<String, String> {
    let trimmed = folder_path.trim();
    if trimmed.is_empty() {
        return Err("Set a backup folder path first (for example, your Google Drive or OneDrive sync folder).".into());
    }
    let dir = Path::new(trimmed);
    if !dir.is_absolute() {
        return Err("Please enter a full folder path (for example: G:\\My Drive\\StreamerKit).".into());
    }
    if dir.exists() && !dir.is_dir() {
        return Err("The chosen path points to a file instead of a folder.".into());
    }
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Could not access backup folder '{}': {e}", dir.display()))?;
    let target = dir.join("streamer-kit-backup.json");
    crate::settings::atomic_write_json(&target, bundle)?;
    Ok(target.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_msg(author: &str, text: &str, badges: &[&str]) -> ChatMessage {
        ChatMessage {
            id: "m1".into(),
            platform: "twitch".into(),
            author: author.into(),
            color: "#9146FF".into(),
            text: text.into(),
            badges: badges.iter().map(|s| s.to_string()).collect(),
            timestamp: Utc::now().to_rfc3339(),
        }
    }

    fn test_np() -> NowPlayingInfo {
        NowPlayingInfo {
            title: "Nightcall".into(),
            artist: "Kavinsky".into(),
            album: "OutRun".into(),
            source_app: "Spotify".into(),
            platform: "spotify".into(),
            is_playing: true,
            position_secs: 42.0,
            duration_secs: 258.0,
            thumbnail_data_url: None,
        }
    }

    #[test]
    fn evaluate_template_handles_variables_and_counters() {
        let mut count = 2;
        let np = test_np();
        let out = evaluate_template(
            "Hey $(user) -> $(touser), playing $(nowplaying) | deaths=$(count +1) | $(points) $(currency)",
            "Alex",
            &["@Nova", "gg"],
            "twitch",
            &np,
            125,
            350,
            "Coins",
            "!song, !lurk",
            &mut count,
        );
        assert_eq!(count, 3);
        assert_eq!(
            out,
            "Hey Alex -> Nova, playing Nightcall - Kavinsky | deaths=3 | 350 Coins"
        );
    }

    #[test]
    fn bot_permissions_and_chat_crud_work() {
        let engine = BotEngine {
            config: Arc::new(Mutex::new(BotConfig::default())),
            loyalty: Arc::new(Mutex::new(HashMap::new())),
            loyalty_dirty: Arc::new(AtomicBool::new(false)),
            redemptions: Arc::new(Mutex::new(VecDeque::new())),
            twitch: Arc::new(TwitchClient::new()),
            youtube: Arc::new(YouTubeClient::new()),
            shutdown: Arc::new(AtomicBool::new(false)),
            started_at: Instant::now(),
            cmd_global_cd: Mutex::new(HashMap::new()),
            cmd_user_cd: Mutex::new(HashMap::new()),
            reward_cd: Mutex::new(HashMap::new()),
            loyalty_msg_cd: Mutex::new(HashMap::new()),
            timer_tracker: Mutex::new(TimerTracker::default()),
        };
        let np = test_np();

        // Viewer cannot run !addcom
        let r_denied = engine.handle_chat_message(&test_msg("viewer1", "!addcom !hi Hello!", &[]), &np, "Streamer");
        assert!(r_denied.matched);
        assert!(r_denied.reply.unwrap_or_default().contains("only Moderators"));

        // Mod can add, run, edit, and delete command
        let r_add = engine.handle_chat_message(&test_msg("mod1", "!addcom !hi Hello $(user)!", &["mod"]), &np, "Streamer");
        assert!(r_add.config_changed);
        let r_run = engine.handle_chat_message(&test_msg("viewer2", "!hi", &[]), &np, "Streamer");
        assert_eq!(r_run.reply.as_deref(), Some("Hello viewer2!"));

        let r_del = engine.handle_chat_message(&test_msg("mod1", "!delcom !hi", &["mod"]), &np, "Streamer");
        assert!(r_del.config_changed);
        let r_gone = engine.handle_chat_message(&test_msg("viewer3", "!hi", &[]), &np, "Streamer");
        assert!(!r_gone.matched);
    }

    #[test]
    fn loyalty_points_and_redeem_deduct_correctly() {
        let engine = BotEngine {
            config: Arc::new(Mutex::new(BotConfig::default())),
            loyalty: Arc::new(Mutex::new(HashMap::new())),
            loyalty_dirty: Arc::new(AtomicBool::new(false)),
            redemptions: Arc::new(Mutex::new(VecDeque::new())),
            twitch: Arc::new(TwitchClient::new()),
            youtube: Arc::new(YouTubeClient::new()),
            shutdown: Arc::new(AtomicBool::new(false)),
            started_at: Instant::now(),
            cmd_global_cd: Mutex::new(HashMap::new()),
            cmd_user_cd: Mutex::new(HashMap::new()),
            reward_cd: Mutex::new(HashMap::new()),
            loyalty_msg_cd: Mutex::new(HashMap::new()),
            timer_tracker: Mutex::new(TimerTracker::default()),
        };
        let np = test_np();

        // Viewer without enough points is rejected cleanly
        let low = engine.handle_chat_message(&test_msg("alice", "!redeem hydrate", &[]), &np, "Streamer");
        assert!(low.reply.unwrap_or_default().contains("need 100"));
        assert!(low.action.is_none());

        // Grant points and redeem
        engine.adjust_viewer_points("alice", 250, "twitch").unwrap();
        let ok = engine.handle_chat_message(&test_msg("alice", "!redeem hydrate", &[]), &np, "Streamer");
        assert!(ok.action.is_some());
        assert_eq!(ok.action.unwrap().action_type, "sound_alert");
        assert_eq!(engine.get_viewer_points("alice"), 155); // 5 from first msg + 250 - 100
    }
}
