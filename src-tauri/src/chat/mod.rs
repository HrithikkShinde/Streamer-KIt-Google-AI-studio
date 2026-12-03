use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static MSG_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_fallback_id(prefix: &str) -> String {
    let seq = MSG_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", Utc::now().timestamp_millis())
}
use tokio::sync::broadcast;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub platform: String, // "twitch", "yt-h", "yt-v", "kick"
    pub author: String,
    pub color: String,
    pub text: String,
    pub badges: Vec<String>,
    pub timestamp: String,
}

fn default_true() -> bool {
    true
}
fn default_sound_volume() -> f32 {
    0.45
}
fn default_sound_cooldown_ms() -> u64 {
    2500
}
fn default_sound_style() -> String {
    "soft_pop".into()
}
fn default_opacity() -> f32 {
    0.85
}
fn default_font_size() -> u32 {
    13
}
fn default_auto_fade_secs() -> u32 {
    10
}
fn default_max_messages() -> u32 {
    6
}
fn default_hud_theme() -> String {
    "minimal".into()
}
fn default_sound_mode() -> String {
    "wakeup".into()
}
fn default_tts_mode() -> String {
    "all".into()
}
fn default_tts_volume() -> f32 {
    0.55
}
fn default_tts_rate() -> f32 {
    1.15
}
fn default_tts_max_chars() -> u32 {
    120
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatConfig {
    #[serde(default)]
    pub twitch_channel: String,
    #[serde(default)]
    pub yt_horizontal_url: String,
    #[serde(default)]
    pub yt_vertical_url: String,
    #[serde(default)]
    pub kick_channel: String,
    #[serde(default)]
    pub kick_chatroom_id: String,
    #[serde(default)]
    pub streamer_name: String,

    // #1 Smart Ghost HUD settings
    #[serde(default = "default_true")]
    pub hide_from_capture: bool,
    #[serde(default = "default_auto_fade_secs")]
    pub auto_fade_secs: u32,
    #[serde(default = "default_true")]
    pub mouse_dodge_enabled: bool,
    #[serde(default = "default_hud_theme")]
    pub hud_theme: String, // "glass" | "minimal"
    #[serde(default = "default_opacity")]
    pub opacity: f32,
    #[serde(default = "default_font_size")]
    pub font_size: u32,
    #[serde(default = "default_max_messages")]
    pub max_messages: u32,
    #[serde(default = "default_true")]
    pub hotkeys_enabled: bool,

    // #3 Private Headphone Audio Cues & Whisper TTS
    #[serde(default = "default_true")]
    pub sound_enabled: bool,
    #[serde(default = "default_sound_mode")]
    pub sound_mode: String, // "wakeup" | "mentions" | "all"
    #[serde(default = "default_sound_style")]
    pub sound_style: String, // "soft_pop" | "crystal_tick" | "platform_tone"
    #[serde(default = "default_sound_volume")]
    pub sound_volume: f32,
    #[serde(default = "default_sound_cooldown_ms")]
    pub sound_cooldown_ms: u64,
    #[serde(default)]
    pub tts_enabled: bool,
    #[serde(default = "default_tts_mode")]
    pub tts_mode: String, // "all" | "mentions_subs"
    #[serde(default = "default_tts_volume")]
    pub tts_volume: f32,
    #[serde(default = "default_tts_rate")]
    pub tts_rate: f32,
    #[serde(default = "default_true")]
    pub tts_read_author: bool,
    #[serde(default = "default_tts_max_chars")]
    pub tts_max_chars: u32,

    // Moderation & Anti-Clutter Filters (protects Ghost HUD, OBS Widget & Whisper TTS)
    #[serde(default = "default_true")]
    pub filter_hide_bots: bool,
    #[serde(default)]
    pub filter_hide_commands: bool,
    #[serde(default)]
    pub filter_block_links: bool,
    #[serde(default)]
    pub filter_block_caps: bool,
    #[serde(default)]
    pub filter_blocked_words: String,
    #[serde(default)]
    pub filter_blocked_users: String,

    // Saved Ghost HUD Window Bounds
    #[serde(default)]
    pub overlay_x: Option<i32>,
    #[serde(default)]
    pub overlay_y: Option<i32>,
    #[serde(default)]
    pub overlay_w: Option<u32>,
    #[serde(default)]
    pub overlay_h: Option<u32>,
}

impl Default for ChatConfig {
    fn default() -> Self {
        Self {
            twitch_channel: String::new(),
            yt_horizontal_url: String::new(),
            yt_vertical_url: String::new(),
            kick_channel: String::new(),
            kick_chatroom_id: String::new(),
            streamer_name: String::new(),
            hide_from_capture: true,
            auto_fade_secs: 10,
            mouse_dodge_enabled: true,
            hud_theme: "minimal".into(),
            opacity: 0.85,
            font_size: 13,
            max_messages: 6,
            hotkeys_enabled: true,
            sound_enabled: true,
            sound_mode: "wakeup".into(),
            sound_style: "soft_pop".into(),
            sound_volume: 0.45,
            sound_cooldown_ms: 2500,
            tts_enabled: false,
            tts_mode: "all".into(),
            tts_volume: 0.55,
            tts_rate: 1.15,
            tts_read_author: true,
            tts_max_chars: 120,
            filter_hide_bots: true,
            filter_hide_commands: false,
            filter_block_links: false,
            filter_block_caps: false,
            filter_blocked_words: String::new(),
            filter_blocked_users: String::new(),
            overlay_x: None,
            overlay_y: None,
            overlay_w: None,
            overlay_h: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChatOverlayState {
    pub visible: bool,
    pub clickthrough: bool,
    pub hide_from_capture: bool,
    pub cursor_hovering: bool,
    pub peeking: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChatStatus {
    pub twitch_connected: bool,
    pub yt_h_connected: bool,
    pub yt_v_connected: bool,
    pub kick_connected: bool,
    pub blocked_count: u64,
    pub last_error: Option<String>,
}

fn chat_config_path() -> PathBuf {
    crate::settings::resolve_config_path("streamer_kit_chat.json")
}

pub struct ChatAggregator {
    pub tx: broadcast::Sender<ChatMessage>,
    pub config: Arc<Mutex<ChatConfig>>,
    pub status: Arc<Mutex<ChatStatus>>,
    pub overlay_state: Arc<Mutex<ChatOverlayState>>,
    pub recent_messages: Arc<Mutex<VecDeque<ChatMessage>>>,
    tasks: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl ChatAggregator {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(256);
        let loaded_cfg = fs::read_to_string(chat_config_path())
            .ok()
            .and_then(|s| serde_json::from_str::<ChatConfig>(&s).ok())
            .unwrap_or_default();

        // Start in Clean Click-Through Locked Mode so turning on Ghost HUD NEVER shows a distracting window box!
        let init_overlay = ChatOverlayState {
            visible: false,
            clickthrough: true,
            hide_from_capture: loaded_cfg.hide_from_capture,
            cursor_hovering: false,
            peeking: false,
        };

        Self {
            tx,
            config: Arc::new(Mutex::new(loaded_cfg)),
            status: Arc::new(Mutex::new(ChatStatus::default())),
            overlay_state: Arc::new(Mutex::new(init_overlay)),
            recent_messages: Arc::new(Mutex::new(VecDeque::with_capacity(64))),
            tasks: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn save_config(&self, cfg: ChatConfig) {
        if let Ok(mut c) = self.config.lock() {
            *c = cfg.clone();
        }
        if let Ok(mut ov) = self.overlay_state.lock() {
            ov.hide_from_capture = cfg.hide_from_capture;
        }
        if let Err(e) = crate::settings::atomic_write_json(&chat_config_path(), &cfg) {
            eprintln!("[StreamerKit] {e}");
        }
    }

    pub fn record_recent(&self, msg: ChatMessage) {
        if let Ok(mut q) = self.recent_messages.lock() {
            if q.iter().any(|existing| existing.id == msg.id) {
                return;
            }
            q.push_back(msg);
            while q.len() > 60 {
                q.pop_front();
            }
        }
    }

    pub fn get_recent(&self) -> Vec<ChatMessage> {
        self.recent_messages
            .lock()
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear_recent(&self) {
        if let Ok(mut q) = self.recent_messages.lock() {
            q.clear();
        }
    }

    pub fn is_message_blocked(&self, msg: &ChatMessage) -> bool {
        let cfg = self.config.lock().unwrap_or_else(|e| e.into_inner());
        let author_low = msg.author.trim().to_lowercase();

        if cfg.filter_hide_bots {
            const KNOWN_BOTS: &[&str] = &[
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
                "kofistreambot",
                "soundalerts",
            ];
            if KNOWN_BOTS.contains(&author_low.as_str()) {
                return true;
            }
        }

        if cfg.filter_hide_commands && msg.text.trim_start().starts_with('!') {
            return true;
        }

        if !cfg.filter_blocked_users.trim().is_empty() {
            for u in cfg.filter_blocked_users.split([',', '\n']) {
                let u_clean = u.trim().trim_start_matches('@').to_lowercase();
                if !u_clean.is_empty() && author_low == u_clean {
                    return true;
                }
            }
        }

        let text_low = msg.text.to_lowercase();
        if cfg.filter_block_links
            && (text_low.contains("http://")
                || text_low.contains("https://")
                || text_low.contains("www.")
                || text_low.contains(".com/")
                || text_low.contains(".gg/")
                || text_low.contains(".tv/")
                || text_low.contains(".xyz")
                || text_low.contains(".ru/"))
        {
            return true;
        }

        if cfg.filter_block_caps {
            let mut alpha = 0usize;
            let mut upper = 0usize;
            for ch in msg.text.chars() {
                if ch.is_alphabetic() {
                    alpha += 1;
                    if ch.is_uppercase() {
                        upper += 1;
                    }
                }
            }
            if alpha >= 8 && (upper * 100 / alpha) >= 80 {
                return true;
            }
        }

        if !cfg.filter_blocked_words.trim().is_empty() {
            for w in cfg.filter_blocked_words.split([',', '\n']) {
                let w_clean = w.trim().to_lowercase();
                if !w_clean.is_empty() && text_low.contains(&w_clean) {
                    return true;
                }
            }
        }

        false
    }

    pub fn record_blocked(&self) {
        if let Ok(mut st) = self.status.lock() {
            st.blocked_count = st.blocked_count.saturating_add(1);
        }
    }

    pub fn push_message(&self, msg: ChatMessage) {
        let _ = self.tx.send(msg);
    }

    pub fn stop_all(&self) {
        if let Ok(mut list) = self.tasks.lock() {
            for h in list.drain(..) {
                h.abort();
            }
        }
        if let Ok(mut st) = self.status.lock() {
            *st = ChatStatus::default();
        }
    }

    pub fn connect(&self, cfg: ChatConfig) -> ChatStatus {
        self.stop_all();
        self.save_config(cfg.clone());

        let mut handles = Vec::new();

        // 1. Twitch IRC WebSocket
        let twitch = extract_twitch_channel(&cfg.twitch_channel);
        if !twitch.is_empty() {
            let tx = self.tx.clone();
            let status = self.status.clone();
            handles.push(tokio::spawn(async move {
                run_twitch_irc(twitch, tx, status).await;
            }));
        }

        // 2. YouTube Horizontal Live Chat
        let yt_h = cfg.yt_horizontal_url.trim().to_string();
        if !yt_h.is_empty() {
            let tx = self.tx.clone();
            let status = self.status.clone();
            handles.push(tokio::spawn(async move {
                run_youtube_chat(yt_h, "yt-h", tx, status).await;
            }));
        }

        // 3. YouTube Vertical (Shorts) Live Chat
        let yt_v = cfg.yt_vertical_url.trim().to_string();
        if !yt_v.is_empty() {
            let tx = self.tx.clone();
            let status = self.status.clone();
            handles.push(tokio::spawn(async move {
                run_youtube_chat(yt_v, "yt-v", tx, status).await;
            }));
        }

        // 4. Kick Pusher WebSocket
        let kick_ch = extract_kick_channel(&cfg.kick_channel);
        let kick_id = cfg.kick_chatroom_id.trim().to_string();
        if !kick_ch.is_empty() || !kick_id.is_empty() {
            let tx = self.tx.clone();
            let status = self.status.clone();
            handles.push(tokio::spawn(async move {
                run_kick_chat(kick_ch, kick_id, tx, status).await;
            }));
        }

        if let Ok(mut list) = self.tasks.lock() {
            *list = handles;
        }
        self.status.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

fn sanitize_channel_slug(raw: &str, allow_dash: bool) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || (allow_dash && *c == '-'))
        .collect::<String>()
        .to_lowercase()
}

fn extract_twitch_channel(input: &str) -> String {
    let s = input.trim().trim_end_matches('/');
    if s.is_empty() {
        return String::new();
    }
    let candidate = if let Some(pos) = s.find("twitch.tv/") {
        s[pos + 10..].split(['/', '?']).next().unwrap_or("")
    } else {
        s
    };
    sanitize_channel_slug(candidate.trim_start_matches('#'), false)
}

fn extract_kick_channel(input: &str) -> String {
    let s = input.trim().trim_end_matches('/');
    if s.is_empty() {
        return String::new();
    }
    let candidate = if let Some(pos) = s.find("kick.com/") {
        s[pos + 9..].split(['/', '?']).next().unwrap_or("")
    } else {
        s
    };
    sanitize_channel_slug(candidate, true)
}

async fn run_twitch_irc(
    channel: String,
    tx: broadcast::Sender<ChatMessage>,
    status: Arc<Mutex<ChatStatus>>,
) {
    const WS_CONNECT_TIMEOUT_SECS: u64 = 15;
    const IDLE_PING_SECS: u64 = 180;
    const PONG_TIMEOUT_SECS: u64 = 30;
    let url = "wss://irc-ws.chat.twitch.tv:443";
    let mut retry_delay_secs: u64 = 3;

    loop {
        let connect_res = tokio::time::timeout(
            std::time::Duration::from_secs(WS_CONNECT_TIMEOUT_SECS),
            tokio_tungstenite::connect_async(url),
        )
        .await;

        match connect_res {
            Ok(Ok((mut ws, _))) => {
                let anon_suffix = 10000
                    + ((std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.subsec_nanos() as u64)
                        .unwrap_or(0)
                        ^ (std::process::id() as u64))
                        % 89999);
                let init_ok = ws
                    .send(Message::Text(
                        "CAP REQ :twitch.tv/tags twitch.tv/commands".into(),
                    ))
                    .await
                    .is_ok()
                    && ws.send(Message::Text("PASS SCHMOOPIIE".into())).await.is_ok()
                    && ws
                        .send(Message::Text(format!("NICK justinfan{anon_suffix}")))
                        .await
                        .is_ok()
                    && ws
                        .send(Message::Text(format!("JOIN #{channel}")))
                        .await
                        .is_ok();

                if init_ok {
                    retry_delay_secs = 3;
                    if let Ok(mut st) = status.lock() {
                        st.twitch_connected = true;
                        st.last_error = None;
                    }

                    let mut awaiting_pong = false;
                    'ws: loop {
                        let wait_secs = if awaiting_pong {
                            PONG_TIMEOUT_SECS
                        } else {
                            IDLE_PING_SECS
                        };
                        match tokio::time::timeout(
                            std::time::Duration::from_secs(wait_secs),
                            ws.next(),
                        )
                        .await
                        {
                            Err(_) => {
                                if awaiting_pong {
                                    break 'ws;
                                }
                                awaiting_pong = true;
                                if ws
                                    .send(Message::Text("PING :tmi.twitch.tv".into()))
                                    .await
                                    .is_err()
                                {
                                    break 'ws;
                                }
                            }
                            Ok(None) => break 'ws,
                            Ok(Some(item)) => {
                                awaiting_pong = false;
                                match item {
                                    Ok(Message::Text(raw)) => {
                                        for line in raw.lines() {
                                            if line.starts_with("PING") {
                                                if ws
                                                    .send(Message::Text("PONG :tmi.twitch.tv".into()))
                                                    .await
                                                    .is_err()
                                                {
                                                    break 'ws;
                                                }
                                                continue;
                                            }
                                            if let Some(parsed) = parse_twitch_privmsg(line) {
                                                let _ = tx.send(parsed);
                                            }
                                        }
                                    }
                                    Ok(Message::Ping(p)) => {
                                        if ws.send(Message::Pong(p)).await.is_err() {
                                            break 'ws;
                                        }
                                    }
                                    Ok(Message::Close(_)) | Err(_) => break 'ws,
                                    _ => {}
                                }
                            }
                        }
                    }
                }
            }
            Ok(Err(e)) => {
                if let Ok(mut st) = status.lock() {
                    st.last_error = Some(format!("Twitch connect error: {e}"));
                }
            }
            Err(_) => {
                if let Ok(mut st) = status.lock() {
                    st.last_error = Some("Twitch connect timed out; retrying...".into());
                }
            }
        }
        if let Ok(mut st) = status.lock() {
            st.twitch_connected = false;
        }
        tokio::time::sleep(std::time::Duration::from_secs(retry_delay_secs)).await;
        retry_delay_secs = (retry_delay_secs * 2).min(15);
    }
}

fn parse_twitch_privmsg(line: &str) -> Option<ChatMessage> {
    if !line.contains(" PRIVMSG #") {
        return None;
    }
    let mut tags: HashMap<&str, &str> = HashMap::new();
    let rest = if let Some(stripped) = line.strip_prefix('@') {
        let (tag_str, after) = stripped.split_once(' ')?;
        for pair in tag_str.split(';') {
            if let Some((k, v)) = pair.split_once('=') {
                tags.insert(k, v);
            }
        }
        after
    } else {
        line
    };

    let (prefix, msg_part) = rest.split_once(" PRIVMSG #")?;
    let (_, text) = msg_part.split_once(" :")?;

    let irc_login = prefix
        .trim()
        .strip_prefix(':')
        .and_then(|p| p.split('!').next())
        .filter(|s| !s.is_empty());

    let author = tags
        .get("display-name")
        .copied()
        .filter(|s| !s.is_empty())
        .or(irc_login)
        .unwrap_or("TwitchUser")
        .to_string();
    let color = sanitize_hex_color(tags.get("color").copied(), "#9146FF");
    let id = tags
        .get("id")
        .copied()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| next_fallback_id("tw"));

    let mut badges = Vec::new();
    if let Some(b) = tags.get("badges") {
        for item in b.split(',') {
            if let Some((name, _)) = item.split_once('/') {
                badges.push(name.to_string());
            }
        }
    }

    let trimmed_text = text.trim();
    if trimmed_text.is_empty() {
        return None;
    }

    Some(ChatMessage {
        id,
        platform: "twitch".into(),
        author,
        color,
        text: trimmed_text.to_string(),
        badges,
        timestamp: Utc::now().to_rfc3339(),
    })
}

fn build_youtube_target_url(input: &str) -> String {
    let s = input.trim();
    if s.is_empty() {
        return String::new();
    }
    if s.starts_with("http://") || s.starts_with("https://") {
        let after_scheme = s
            .strip_prefix("https://")
            .or_else(|| s.strip_prefix("http://"))
            .unwrap_or("");
        let (authority, path_and_query) = match after_scheme.find(['/', '?', '#']) {
            Some(idx) => (&after_scheme[..idx], &after_scheme[idx..]),
            None => (after_scheme, ""),
        };
        if authority.is_empty()
            || authority.contains('@')
            || authority.contains(':')
            || authority.chars().any(char::is_whitespace)
        {
            return String::new();
        }
        let host = authority.to_ascii_lowercase();
        let allowed_host = matches!(
            host.as_str(),
            "youtube.com" | "www.youtube.com" | "m.youtube.com" | "youtu.be"
        );
        if !allowed_host {
            return String::new();
        }
        let normalized = format!("https://{host}{path_and_query}");
        let path_only = path_and_query
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .trim_end_matches('/');
        if host != "youtu.be"
            && path_only.starts_with("/@")
            && !path_only.ends_with("/live")
            && !path_only.contains("/watch")
        {
            return format!("https://{host}{path_only}/live");
        }
        return normalized;
    }
    if s.starts_with('@') {
        let handle: String = s
            .trim_end_matches("/live")
            .trim_end_matches('/')
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '@' | '_' | '-' | '.'))
            .collect();
        if handle.len() <= 1 {
            return String::new();
        }
        return format!("https://www.youtube.com/{handle}/live");
    }
    if let Some(pos) = s.find("youtube.com/@") {
        let rest: String = s[pos + "youtube.com/".len()..]
            .trim_end_matches("/live")
            .trim_end_matches('/')
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '@' | '_' | '-' | '.'))
            .collect();
        if rest.len() <= 1 {
            return String::new();
        }
        return format!("https://www.youtube.com/{rest}/live");
    }
    // Extract Video ID if partial path or bare 11-char ID
    let vid = if let Some(pos) = s.find("v=") {
        s[pos + 2..].split('&').next().unwrap_or("")
    } else if let Some(pos) = s.find("youtu.be/") {
        s[pos + 9..].split('?').next().unwrap_or("")
    } else if let Some(pos) = s.find("/live/") {
        s[pos + 6..].split('?').next().unwrap_or("")
    } else if let Some(pos) = s.find("/shorts/") {
        s[pos + 8..].split('?').next().unwrap_or("")
    } else {
        s
    };
    let clean_vid: String = vid
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if clean_vid.is_empty() {
        return String::new();
    }
    format!("https://www.youtube.com/watch?v={clean_vid}")
}

/// Zero-API-key YouTube Live Chat poller using Innertube `get_live_chat` continuation
/// Automatically retries with capped backoff if the stream is not yet live or temporarily drops.
async fn run_youtube_chat(
    raw_input: String,
    platform_tag: &'static str,
    tx: broadcast::Sender<ChatMessage>,
    status: Arc<Mutex<ChatStatus>>,
) {
    let watch_url = build_youtube_target_url(&raw_input);
    if watch_url.is_empty() {
        let mut st = status.lock().unwrap_or_else(|e| e.into_inner());
        st.last_error = Some(format!("YouTube ({platform_tag}): invalid YouTube URL/ID"));
        return;
    }

    let yt_redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("Too many redirects while loading YouTube live stream");
        }
        let u = attempt.url();
        let trusted_host = u
            .host_str()
            .map(|h| {
                let low = h.to_ascii_lowercase();
                low == "youtube.com"
                    || low.ends_with(".youtube.com")
                    || low == "youtu.be"
                    || low == "consent.youtube.com"
                    || low == "google.com"
                    || low.ends_with(".google.com")
            })
            .unwrap_or(false);
        if u.scheme() == "https" && trusted_host {
            attempt.follow()
        } else {
            attempt.error("Blocked redirect outside YouTube")
        }
    });

    let client = reqwest::Client::builder()
        .redirect(yt_redirect_policy)
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .build()
        .unwrap_or_default();

    let mut retry_delay_secs: u64 = 3;

    loop {
        let html = match client.get(&watch_url).send().await {
            Ok(resp) => resp.text().await.unwrap_or_default(),
            Err(e) => {
                {
                    let mut st = status.lock().unwrap_or_else(|e| e.into_inner());
                    st.last_error = Some(format!("YouTube ({platform_tag}) fetch error: {e}"));
                }
                tokio::time::sleep(std::time::Duration::from_secs(retry_delay_secs)).await;
                retry_delay_secs = (retry_delay_secs * 2).min(15);
                continue;
            }
        };

        let api_key = extract_between(&html, "\"INNERTUBE_API_KEY\":\"", "\"")
            .filter(|k| {
                !k.is_empty()
                    && k.len() <= 128
                    && k.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            })
            .unwrap_or_default();
        // Anchor continuation lookup strictly inside liveChatRenderer / liveChatContinuation
        // so non-live pages never pick up comment or recommendation continuation tokens.
        let mut continuation = html
            .find("\"liveChatRenderer\"")
            .and_then(|pos| extract_between(&html[pos..], "\"continuation\":\"", "\""))
            .or_else(|| {
                html.find("\"liveChatContinuation\"")
                    .and_then(|pos| extract_between(&html[pos..], "\"continuation\":\"", "\""))
            })
            .unwrap_or_default();

        if api_key.is_empty() || continuation.is_empty() {
            {
                let mut st = status.lock().unwrap_or_else(|e| e.into_inner());
                if platform_tag == "yt-h" {
                    st.yt_h_connected = false;
                } else {
                    st.yt_v_connected = false;
                }
                st.last_error = Some(format!(
                    "YouTube ({platform_tag}): waiting for active live chat at '{raw_input}'..."
                ));
            }
            tokio::time::sleep(std::time::Duration::from_secs(retry_delay_secs)).await;
            retry_delay_secs = (retry_delay_secs * 2).min(15);
            continue;
        }

        retry_delay_secs = 3;
        {
            let mut st = status.lock().unwrap_or_else(|e| e.into_inner());
            if platform_tag == "yt-h" {
                st.yt_h_connected = true;
            } else {
                st.yt_v_connected = true;
            }
            st.last_error = None;
        }

        let client_version = extract_between(&html, "\"INNERTUBE_CLIENT_VERSION\":\"", "\"")
            .filter(|v| {
                !v.is_empty()
                    && v.len() <= 48
                    && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            })
            .unwrap_or_else(|| "2.20250101.00.00".to_string());

        let endpoint =
            format!("https://www.youtube.com/youtubei/v1/live_chat/get_live_chat?key={api_key}");
        let mut consecutive_poll_errors: u32 = 0;

        loop {
            let body = serde_json::json!({
                "context": {
                    "client": {
                        "clientName": "WEB",
                        "clientVersion": client_version
                    }
                },
                "continuation": continuation
            });

            let resp = match client.post(&endpoint).json(&body).send().await {
                Ok(r) => r,
                Err(e) => {
                    consecutive_poll_errors += 1;
                    if consecutive_poll_errors >= 5 {
                        let mut st = status.lock().unwrap_or_else(|e| e.into_inner());
                        st.last_error = Some(format!(
                            "YouTube ({platform_tag}) poll network error: {e} — reconnecting..."
                        ));
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                    continue;
                }
            };

            if !resp.status().is_success() {
                let code = resp.status();
                consecutive_poll_errors += 1;
                if consecutive_poll_errors >= 3 || code.as_u16() == 403 || code.as_u16() == 429 {
                    let mut st = status.lock().unwrap_or_else(|e| e.into_inner());
                    st.last_error = Some(format!(
                        "YouTube ({platform_tag}) returned HTTP {code} — refreshing session..."
                    ));
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                continue;
            }

            let json: serde_json::Value = match resp.json().await {
                Ok(v) => v,
                Err(e) => {
                    consecutive_poll_errors += 1;
                    if consecutive_poll_errors >= 5 {
                        let mut st = status.lock().unwrap_or_else(|e| e.into_inner());
                        st.last_error = Some(format!(
                            "YouTube ({platform_tag}) invalid response ({e}) — refreshing..."
                        ));
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                    continue;
                }
            };

            consecutive_poll_errors = 0;

            let chat_cont = &json["continuationContents"]["liveChatContinuation"];
            if let Some(actions) = chat_cont["actions"].as_array() {
                for act in actions {
                    let item = &act["addChatItemAction"]["item"];
                    let (renderer, is_superchat) =
                        if item["liveChatTextMessageRenderer"].is_object() {
                            (&item["liveChatTextMessageRenderer"], false)
                        } else if item["liveChatPaidMessageRenderer"].is_object() {
                            (&item["liveChatPaidMessageRenderer"], true)
                        } else {
                            continue;
                        };

                    let author = renderer["authorName"]["simpleText"]
                        .as_str()
                        .unwrap_or("YouTubeUser")
                        .to_string();
                    let id = renderer["id"]
                        .as_str()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| next_fallback_id(platform_tag));
                    let mut text = String::new();
                    if is_superchat {
                        if let Some(amt) = renderer["purchaseAmountText"]["simpleText"].as_str() {
                            text.push_str(&format!("[{amt}] "));
                        }
                    }
                    if let Some(runs) = renderer["message"]["runs"].as_array() {
                        for r in runs {
                            if let Some(t) = r["text"].as_str() {
                                text.push_str(t);
                            } else if let Some(em) = r["emoji"]["shortcuts"][0].as_str() {
                                text.push_str(em);
                            }
                        }
                    }
                    if !text.is_empty() {
                        let mut badges = vec![platform_tag.to_uppercase()];
                        if is_superchat {
                            badges.push("SUPERCHAT".into());
                        }
                        let _ = tx.send(ChatMessage {
                            id,
                            platform: platform_tag.into(),
                            author,
                            color: if is_superchat {
                                "#FACC15".into()
                            } else if platform_tag == "yt-h" {
                                "#FF4E45".into()
                            } else {
                                "#FF8A00".into()
                            },
                            text,
                            badges,
                            timestamp: Utc::now().to_rfc3339(),
                        });
                    }
                }
            }

            // Advance continuation token
            let next_cont =
                chat_cont["continuations"][0]["invalidationContinuationData"]["continuation"]
                    .as_str()
                    .or_else(|| {
                        chat_cont["continuations"][0]["timedContinuationData"]["continuation"]
                            .as_str()
                    });
            if let Some(nc) = next_cont {
                continuation = nc.to_string();
            } else {
                // Re-fetch watch page to obtain a fresh continuation token
                break;
            }

            let wait_ms = chat_cont["continuations"][0]["timedContinuationData"]["timeoutMs"]
                .as_u64()
                .or_else(|| {
                    chat_cont["continuations"][0]["invalidationContinuationData"]["timeoutMs"]
                        .as_u64()
                })
                .unwrap_or(2000)
                .clamp(1000, 6000);
            tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
        }

        {
            let mut st = status.lock().unwrap_or_else(|e| e.into_inner());
            if platform_tag == "yt-h" {
                st.yt_h_connected = false;
            } else {
                st.yt_v_connected = false;
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(retry_delay_secs)).await;
        retry_delay_secs = (retry_delay_secs * 2).min(15);
    }
}

fn extract_between(haystack: &str, start: &str, end: &str) -> Option<String> {
    let s = haystack.find(start)? + start.len();
    let e = haystack[s..].find(end)?;
    Some(haystack[s..s + e].to_string())
}

async fn run_kick_chat(
    channel: String,
    explicit_chatroom_id: String,
    tx: broadcast::Sender<ChatMessage>,
    status: Arc<Mutex<ChatStatus>>,
) {
    const WS_CONNECT_TIMEOUT_SECS: u64 = 15;
    const IDLE_PING_SECS: u64 = 60;
    const PONG_TIMEOUT_SECS: u64 = 30;
    let ws_url =
        "wss://ws-us2.pusher.com/app/32cbd69e4b950bf97679?protocol=7&client=js&version=8.4.0&flash=false";

    let kick_redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 3 {
            return attempt.error("Too many redirects from Kick API");
        }
        let url = attempt.url();
        let is_https = url.scheme() == "https";
        let host_ok = url.host_str().map(is_allowed_kick_host).unwrap_or(false);
        if is_https && host_ok {
            attempt.follow()
        } else {
            attempt.error("Blocked Kick redirect to untrusted host")
        }
    });

    let client = reqwest::Client::builder()
        .redirect(kick_redirect_policy)
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .build()
        .unwrap_or_default();

    let mut resolved_chatroom_id: String = explicit_chatroom_id
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    let mut retry_delay_secs: u64 = 3;

    loop {
        if resolved_chatroom_id.is_empty() {
            if channel.is_empty() {
                if let Ok(mut st) = status.lock() {
                    st.kick_connected = false;
                    st.last_error = Some(
                        "Kick: enter a valid Kick channel name or numeric Chatroom ID.".into(),
                    );
                }
                return;
            }
            let url = format!("https://kick.com/api/v2/channels/{channel}");
            let mut resolve_err: Option<String> = None;
            match client.get(&url).send().await {
                Ok(resp) => {
                    let status_code = resp.status();
                    if !status_code.is_success() {
                        resolve_err = Some(format!("HTTP {status_code}"));
                    } else {
                        match resp.json::<serde_json::Value>().await {
                            Ok(v) => {
                                if let Some(id) = v["chatroom"]["id"].as_u64() {
                                    resolved_chatroom_id = id.to_string();
                                } else {
                                    resolve_err = Some("missing chatroom ID in API response".into());
                                }
                            }
                            Err(e) => {
                                resolve_err = Some(format!("invalid API JSON ({e})"));
                            }
                        }
                    }
                }
                Err(e) => {
                    resolve_err = Some(e.to_string());
                }
            }

            if resolved_chatroom_id.is_empty() {
                let detail = resolve_err
                    .map(|r| format!(" ({r})"))
                    .unwrap_or_default();
                if let Ok(mut st) = status.lock() {
                    st.kick_connected = false;
                    st.last_error = Some(format!(
                        "Kick: could not auto-resolve chatroom ID for '{channel}'{detail} — retrying. Enter Kick Chatroom ID directly if blocked."
                    ));
                }
                tokio::time::sleep(std::time::Duration::from_secs(retry_delay_secs)).await;
                retry_delay_secs = (retry_delay_secs * 2).min(15);
                continue;
            }
        }

        let connect_res = tokio::time::timeout(
            std::time::Duration::from_secs(WS_CONNECT_TIMEOUT_SECS),
            tokio_tungstenite::connect_async(ws_url),
        )
        .await;

        match connect_res {
            Ok(Ok((mut ws, _))) => {
                let sub = serde_json::json!({
                    "event": "pusher:subscribe",
                    "data": {
                        "auth": "",
                        "channel": format!("chatrooms.{resolved_chatroom_id}.v2")
                    }
                });
                if ws.send(Message::Text(sub.to_string())).await.is_ok() {
                    retry_delay_secs = 3;
                    if let Ok(mut st) = status.lock() {
                        st.kick_connected = true;
                        st.last_error = None;
                    }

                    let mut awaiting_pong = false;
                    loop {
                        let wait_secs = if awaiting_pong {
                            PONG_TIMEOUT_SECS
                        } else {
                            IDLE_PING_SECS
                        };
                        match tokio::time::timeout(
                            std::time::Duration::from_secs(wait_secs),
                            ws.next(),
                        )
                        .await
                        {
                            Err(_) => {
                                if awaiting_pong {
                                    break;
                                }
                                awaiting_pong = true;
                                if ws
                                    .send(Message::Text(
                                        r#"{"event":"pusher:ping","data":{}}"#.into(),
                                    ))
                                    .await
                                    .is_err()
                                {
                                    break;
                                }
                            }
                            Ok(None) => break,
                            Ok(Some(item)) => {
                                awaiting_pong = false;
                                match item {
                                    Ok(Message::Text(raw)) => {
                                        if let Ok(ev) = serde_json::from_str::<serde_json::Value>(&raw) {
                                            let ev_name = ev["event"].as_str().unwrap_or("");
                                            if ev_name == "pusher:ping" {
                                                if ws
                                                    .send(Message::Text(
                                                        r#"{"event":"pusher:pong","data":{}}"#.into(),
                                                    ))
                                                    .await
                                                    .is_err()
                                                {
                                                    break;
                                                }
                                                continue;
                                            }
                                            if ev_name == "App\\Events\\ChatMessageEvent" {
                                                if let Some(data_str) = ev["data"].as_str() {
                                                    if let Ok(data) =
                                                        serde_json::from_str::<serde_json::Value>(data_str)
                                                    {
                                                        let author = data["sender"]["username"]
                                                            .as_str()
                                                            .unwrap_or("KickUser")
                                                            .to_string();
                                                        let color = sanitize_hex_color(
                                                            data["sender"]["identity"]["color"]
                                                                .as_str(),
                                                            "#53FC18",
                                                        );
                                                        let text =
                                                            data["content"].as_str().unwrap_or("").to_string();
                                                        let id = data["id"]
                                                            .as_str()
                                                            .map(|s| s.to_string())
                                                            .unwrap_or_else(|| next_fallback_id("kick"));
                                                        if !text.is_empty() {
                                                            let _ = tx.send(ChatMessage {
                                                                id,
                                                                platform: "kick".into(),
                                                                author,
                                                                color,
                                                                text,
                                                                badges: vec!["KICK".into()],
                                                                timestamp: Utc::now().to_rfc3339(),
                                                            });
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    Ok(Message::Ping(p)) => {
                                        if ws.send(Message::Pong(p)).await.is_err() {
                                            break;
                                        }
                                    }
                                    Ok(Message::Close(_)) | Err(_) => break,
                                    _ => {}
                                }
                            }
                        }
                    }
                }
            }
            Ok(Err(e)) => {
                if let Ok(mut st) = status.lock() {
                    st.last_error = Some(format!("Kick WS error: {e}"));
                }
            }
            Err(_) => {
                if let Ok(mut st) = status.lock() {
                    st.last_error = Some("Kick WS connect timed out; retrying...".into());
                }
            }
        }

        if let Ok(mut st) = status.lock() {
            st.kick_connected = false;
        }
        tokio::time::sleep(std::time::Duration::from_secs(retry_delay_secs)).await;
        retry_delay_secs = (retry_delay_secs * 2).min(15);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_url_validator_rejects_spoofed_hosts() {
        assert_eq!(
            build_youtube_target_url("https://evil.example/youtube.com/watch?v=abc12345678"),
            ""
        );
        assert_eq!(
            build_youtube_target_url("http://127.0.0.1:8080/youtube.com/live"),
            ""
        );
        assert_eq!(
            build_youtube_target_url("https://youtube.com@evil.example/live"),
            ""
        );
        assert_eq!(
            build_youtube_target_url("https://www.youtube.com/@MyChannel"),
            "https://www.youtube.com/@MyChannel/live"
        );
        assert_eq!(
            build_youtube_target_url("https://www.youtube.com/@MyChannel?si=share123"),
            "https://www.youtube.com/@MyChannel/live"
        );
        assert_eq!(
            build_youtube_target_url("http://youtu.be/dQw4w9WgXcQ"),
            "https://youtu.be/dQw4w9WgXcQ"
        );
        assert_eq!(
            build_youtube_target_url("dQw4w9WgXcQ"),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
    }

    #[test]
    fn twitch_parser_falls_back_to_irc_login_when_display_name_blank() {
        let line = "@badge-info=;badges=moderator/1;color=#00FF7F;display-name=;id=msg-1 :coolviewer!coolviewer@coolviewer.tmi.twitch.tv PRIVMSG #streamer :gg wp!";
        let parsed = parse_twitch_privmsg(line).expect("should parse valid PRIVMSG");
        assert_eq!(parsed.author, "coolviewer");
        assert_eq!(parsed.text, "gg wp!");
        assert_eq!(parsed.badges, vec!["moderator".to_string()]);

        let blank_line = "@badge-info=;badges=;color=#FFFFFF;display-name=User;id=msg-2 :user!user@user.tmi.twitch.tv PRIVMSG #streamer :   ";
        assert!(parse_twitch_privmsg(blank_line).is_none());
    }

    #[test]
    fn sanitizes_untrusted_chat_colors_and_kick_redirect_hosts() {
        let injected = "@badge-info=;badges=;color=red;background:url(https://evil.example);display-name=Mallory;id=msg-3 :m!m@m.tmi.twitch.tv PRIVMSG #streamer :hi";
        let parsed = parse_twitch_privmsg(injected).expect("should parse message");
        assert_eq!(parsed.color, "#9146FF");

        assert_eq!(sanitize_hex_color(Some("#00FF7F"), "#9146FF"), "#00FF7F");
        assert_eq!(sanitize_hex_color(Some("#abc"), "#9146FF"), "#abc");
        assert_eq!(sanitize_hex_color(Some("javascript:alert(1)"), "#53FC18"), "#53FC18");
        assert_eq!(sanitize_hex_color(Some("#12345678"), "#53FC18"), "#53FC18");

        assert!(is_allowed_kick_host("kick.com"));
        assert!(is_allowed_kick_host("www.kick.com"));
        assert!(!is_allowed_kick_host("kick.com.evil.example"));
        assert!(!is_allowed_kick_host("127.0.0.1"));
    }
}

fn sanitize_hex_color(raw: Option<&str>, fallback: &str) -> String {
    if let Some(s) = raw.map(str::trim) {
        let bytes = s.as_bytes();
        if (bytes.len() == 4 || bytes.len() == 7)
            && bytes[0] == b'#'
            && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
        {
            return s.to_string();
        }
    }
    fallback.to_string()
}

fn is_allowed_kick_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "kick.com" || h.ends_with(".kick.com")
}
