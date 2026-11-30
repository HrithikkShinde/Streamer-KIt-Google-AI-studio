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
    14
}
fn default_auto_fade_secs() -> u32 {
    12
}
fn default_max_messages() -> u32 {
    8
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
        if let Ok(json) = serde_json::to_string_pretty(&cfg) {
            let _ = fs::write(chat_config_path(), json);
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
        let cfg = self.config.lock().map(|g| g.clone()).unwrap_or_default();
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
            for u in cfg.filter_blocked_users.split(',') {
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
            if alpha >= 12 && (upper * 100 / alpha) >= 75 {
                return true;
            }
        }

        if !cfg.filter_blocked_words.trim().is_empty() {
            for w in cfg.filter_blocked_words.split(',') {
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
    let url = "wss://irc-ws.chat.twitch.tv:443";
    loop {
        match tokio_tungstenite::connect_async(url).await {
            Ok((mut ws, _)) => {
                let _ = ws
                    .send(Message::Text(
                        "CAP REQ :twitch.tv/tags twitch.tv/commands".into(),
                    ))
                    .await;
                let _ = ws.send(Message::Text("PASS SCHMOOPIIE".into())).await;
                let _ = ws.send(Message::Text("NICK justinfan73921".into())).await;
                let _ = ws.send(Message::Text(format!("JOIN #{channel}"))).await;

                if let Ok(mut st) = status.lock() {
                    st.twitch_connected = true;
                }

                while let Some(item) = ws.next().await {
                    match item {
                        Ok(Message::Text(raw)) => {
                            for line in raw.lines() {
                                if line.starts_with("PING") {
                                    let _ = ws
                                        .send(Message::Text("PONG :tmi.twitch.tv".into()))
                                        .await;
                                    continue;
                                }
                                if let Some(parsed) = parse_twitch_privmsg(line) {
                                    let _ = tx.send(parsed);
                                }
                            }
                        }
                        Ok(Message::Ping(p)) => {
                            let _ = ws.send(Message::Pong(p)).await;
                        }
                        Ok(Message::Close(_)) | Err(_) => break,
                        _ => {}
                    }
                }
            }
            Err(e) => {
                if let Ok(mut st) = status.lock() {
                    st.last_error = Some(format!("Twitch connect error: {e}"));
                }
            }
        }
        if let Ok(mut st) = status.lock() {
            st.twitch_connected = false;
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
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

    let (_, msg_part) = rest.split_once(" PRIVMSG #")?;
    let (_, text) = msg_part.split_once(" :")?;

    let author = tags
        .get("display-name")
        .copied()
        .filter(|s| !s.is_empty())
        .unwrap_or("TwitchUser")
        .to_string();
    let color = tags
        .get("color")
        .copied()
        .filter(|s| !s.is_empty())
        .unwrap_or("#9146FF")
        .to_string();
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

    Some(ChatMessage {
        id,
        platform: "twitch".into(),
        author,
        color,
        text: text.trim().to_string(),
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
        let lower = s.to_lowercase();
        if !(lower.contains("youtube.com/") || lower.contains("youtu.be/")) {
            return String::new();
        }
        if s.contains("youtube.com/@") && !s.ends_with("/live") && !s.contains("/watch") {
            return format!("{}/live", s.trim_end_matches('/'));
        }
        return s.to_string();
    }
    if s.starts_with('@') {
        let handle = s.trim_end_matches("/live").trim_end_matches('/');
        return format!("https://www.youtube.com/{handle}/live");
    }
    if let Some(pos) = s.find("youtube.com/@") {
        let rest = s[pos..].trim_end_matches("/live").trim_end_matches('/');
        return format!("https://www.{rest}/live");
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
async fn run_youtube_chat(
    raw_input: String,
    platform_tag: &'static str,
    tx: broadcast::Sender<ChatMessage>,
    status: Arc<Mutex<ChatStatus>>,
) {
    let watch_url = build_youtube_target_url(&raw_input);
    if watch_url.is_empty() {
        if let Ok(mut st) = status.lock() {
            st.last_error = Some(format!("YouTube ({platform_tag}): invalid YouTube URL/ID"));
        }
        return;
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .build()
        .unwrap_or_default();

    let html = match client.get(&watch_url).send().await {
        Ok(resp) => resp.text().await.unwrap_or_default(),
        Err(e) => {
            if let Ok(mut st) = status.lock() {
                st.last_error = Some(format!("YouTube ({platform_tag}) fetch error: {e}"));
            }
            return;
        }
    };

    let api_key = extract_between(&html, "\"INNERTUBE_API_KEY\":\"", "\"").unwrap_or_default();
    let mut continuation = extract_between(&html, "\"continuation\":\"", "\"").unwrap_or_default();

    if api_key.is_empty() || continuation.is_empty() {
        if let Ok(mut st) = status.lock() {
            st.last_error = Some(format!(
                "YouTube ({platform_tag}): no active live chat found at '{raw_input}'"
            ));
        }
        return;
    }

    if let Ok(mut st) = status.lock() {
        if platform_tag == "yt-h" {
            st.yt_h_connected = true;
        } else {
            st.yt_v_connected = true;
        }
    }

    let endpoint =
        format!("https://www.youtube.com/youtubei/v1/live_chat/get_live_chat?key={api_key}");

    loop {
        let body = serde_json::json!({
            "context": {
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20250101.00.00"
                }
            },
            "continuation": continuation
        });

        let Ok(resp) = client.post(&endpoint).json(&body).send().await else {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            continue;
        };

        let Ok(json): Result<serde_json::Value, _> = resp.json().await else {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            continue;
        };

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
                    chat_cont["continuations"][0]["timedContinuationData"]["continuation"].as_str()
                });
        if let Some(nc) = next_cont {
            continuation = nc.to_string();
        } else {
            break;
        }

        let wait_ms = chat_cont["continuations"][0]["timedContinuationData"]["timeoutMs"]
            .as_u64()
            .or_else(|| {
                chat_cont["continuations"][0]["invalidationContinuationData"]["timeoutMs"].as_u64()
            })
            .unwrap_or(2000)
            .clamp(1000, 6000);
        tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
    }

    if let Ok(mut st) = status.lock() {
        if platform_tag == "yt-h" {
            st.yt_h_connected = false;
        } else {
            st.yt_v_connected = false;
        }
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
    let chatroom_id = {
        let explicit_digits: String = explicit_chatroom_id
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect();
        if !explicit_digits.is_empty() {
            explicit_digits
        } else {
            // Attempt Kick v2 channel lookup
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
                .build()
                .unwrap_or_default();
            let url = format!("https://kick.com/api/v2/channels/{channel}");
            match client.get(&url).send().await {
                Ok(resp) => resp
                    .json::<serde_json::Value>()
                    .await
                    .ok()
                    .and_then(|v| v["chatroom"]["id"].as_u64().map(|id| id.to_string()))
                    .unwrap_or_default(),
                Err(_) => String::new(),
            }
        }
    };

    if chatroom_id.is_empty() {
        if let Ok(mut st) = status.lock() {
            st.last_error = Some(format!(
                "Kick: could not auto-resolve chatroom ID for '{channel}'. Enter Kick Chatroom ID directly."
            ));
        }
        return;
    }

    let ws_url =
        "wss://ws-us2.pusher.com/app/32cbd69e4b950bf97679?protocol=7&client=js&version=8.4.0&flash=false";
    loop {
        match tokio_tungstenite::connect_async(ws_url).await {
            Ok((mut ws, _)) => {
                let sub = serde_json::json!({
                    "event": "pusher:subscribe",
                    "data": {
                        "auth": "",
                        "channel": format!("chatrooms.{chatroom_id}.v2")
                    }
                });
                let _ = ws.send(Message::Text(sub.to_string())).await;
                if let Ok(mut st) = status.lock() {
                    st.kick_connected = true;
                }

                while let Some(item) = ws.next().await {
                    match item {
                        Ok(Message::Text(raw)) => {
                            if let Ok(ev) = serde_json::from_str::<serde_json::Value>(&raw) {
                                let ev_name = ev["event"].as_str().unwrap_or("");
                                if ev_name == "pusher:ping" {
                                    let _ = ws
                                        .send(Message::Text(r#"{"event":"pusher:pong","data":{}}"#.into()))
                                        .await;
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
                                            let color = data["sender"]["identity"]["color"]
                                                .as_str()
                                                .unwrap_or("#53FC18")
                                                .to_string();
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
                            let _ = ws.send(Message::Pong(p)).await;
                        }
                        Ok(Message::Close(_)) | Err(_) => break,
                        _ => {}
                    }
                }
            }
            Err(e) => {
                if let Ok(mut st) = status.lock() {
                    st.last_error = Some(format!("Kick WS error: {e}"));
                }
            }
        }

        if let Ok(mut st) = status.lock() {
            st.kick_connected = false;
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}
