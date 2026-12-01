//! Single-Account YouTube OAuth 2.0 (Loopback PKCE, RFC 7636 + RFC 8252) & YouTube Data API v3 client.
//! - Reading YouTube chat stays on zero-quota Innertube (`chat/mod.rs`).
//! - Replying to commands (`yt-h` vs `yt-v` strictly isolated) & updating live stream title/description
//!   uses official Google OAuth tokens encrypted locally via Windows DPAPI (never exported to backups).

use super::crypto::{protect_secret, unprotect_secret};
use crate::sha256::sha256_bytes;
use base64::Engine as _;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const YT_API_BASE: &str = "https://www.googleapis.com/youtube/v3";
const YT_SCOPE: &str = "https://www.googleapis.com/auth/youtube.force-ssl";
const DAILY_QUOTA_LIMIT: u32 = 10_000;
const QUOTA_COST_CHAT_INSERT: u32 = 50;
const QUOTA_COST_BROADCAST_UPDATE: u32 = 50;
const QUOTA_COST_READ: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YouTubeStoredAuth {
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
    pub access_token: String,
    pub refresh_token: String,
    pub channel_id: String,
    pub channel_title: String,
    pub expires_at_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct YouTubeAuthStatus {
    pub connected: bool,
    pub client_id: String,
    pub channel_id: String,
    pub channel_title: String,
    pub quota_used_today: u32,
    pub quota_daily_limit: u32,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YouTubeBroadcastInfo {
    pub id: String,
    pub title: String,
    pub description: String,
    pub live_chat_id: String,
    pub life_cycle_status: String,
}

#[derive(Debug, Clone)]
struct CachedChatId {
    live_chat_id: String,
    fetched_at: Instant,
}

#[derive(Debug, Clone)]
struct DailyQuotaTracker {
    day_key: String,
    units_used: u32,
}

fn youtube_auth_path() -> PathBuf {
    crate::settings::resolve_config_path("streamer_kit_youtube_auth.dat")
}

pub fn load_stored_youtube_auth() -> Option<YouTubeStoredAuth> {
    let raw = std::fs::read_to_string(youtube_auth_path()).ok()?;
    let bytes = unprotect_secret(&raw).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save_stored_youtube_auth(auth: &YouTubeStoredAuth) -> Result<(), String> {
    let json_bytes = serde_json::to_vec(auth)
        .map_err(|e| format!("Failed to serialize YouTube auth: {e}"))?;
    let protected = protect_secret(&json_bytes)?;
    let path = youtube_auth_path();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let tmp = path.with_file_name(format!(
        "streamer_kit_youtube_auth.dat.tmp.{}",
        std::process::id()
    ));
    std::fs::write(&tmp, protected.as_bytes())
        .map_err(|e| format!("Failed to write encrypted YouTube token file: {e}"))?;
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&path);
        std::fs::rename(&tmp, &path)
            .map_err(|e| format!("Failed to save encrypted YouTube token file: {e}"))?;
    }
    Ok(())
}

pub fn clear_stored_youtube_auth() {
    let _ = std::fs::remove_file(youtube_auth_path());
}

pub fn is_valid_google_client_id(client_id: &str) -> bool {
    let c = client_id.trim();
    c.len() >= 16
        && c.len() <= 200
        && c.chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | '_'))
}

/// Extracts an 11-char YouTube video ID from a watch/live/shorts/youtu.be URL or raw video ID.
pub fn extract_youtube_video_id(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() || s.starts_with('@') || s.contains("/@") {
        return None;
    }
    let raw = if let Some(pos) = s.find("v=") {
        s[pos + 2..].split(['&', '#', '/']).next().unwrap_or("")
    } else if let Some(pos) = s.find("youtu.be/") {
        s[pos + 9..].split(['?', '#', '/']).next().unwrap_or("")
    } else if let Some(pos) = s.find("/live/") {
        s[pos + 6..].split(['?', '#', '/']).next().unwrap_or("")
    } else if let Some(pos) = s.find("/shorts/") {
        s[pos + 8..].split(['?', '#', '/']).next().unwrap_or("")
    } else if !s.contains('/') && !s.contains('.') {
        s
    } else {
        return None;
    };
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if clean.len() >= 8 && clean.len() <= 20 {
        Some(clean)
    } else {
        None
    }
}

fn generate_random_urlsafe(num_bytes: usize) -> String {
    // Combine OS/process entropy with SHA-256 chaining (zero extra RNG crate needed)
    let mut out = Vec::with_capacity(num_bytes);
    let mut counter: u64 = 0;
    while out.len() < num_bytes {
        counter = counter.wrapping_add(1);
        let now_ns = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let stack_addr = (&counter as *const u64) as usize;
        let seed = format!(
            "{}:{}:{}:{:?}:{}",
            now_ns,
            std::process::id(),
            stack_addr,
            std::thread::current().id(),
            counter
        );
        let hash = sha256_bytes(seed.as_bytes());
        out.extend_from_slice(&hash);
    }
    out.truncate(num_bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(out)
}

fn url_encode_component(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len() + 16);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    encoded
}

fn url_decode_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_query_params(request_line: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let path = request_line.split_whitespace().nth(1).unwrap_or("");
    let Some((_, query)) = path.split_once('?') else {
        return map;
    };
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(url_decode_component(k), url_decode_component(v));
        }
    }
    map
}

pub struct YouTubeClient {
    http: reqwest::Client,
    auth: Arc<Mutex<Option<YouTubeStoredAuth>>>,
    last_error: Arc<Mutex<Option<String>>>,
    send_timestamps: Arc<Mutex<VecDeque<Instant>>>,
    chat_id_cache: Arc<Mutex<HashMap<String, CachedChatId>>>,
    quota: Arc<Mutex<DailyQuotaTracker>>,
}

impl YouTubeClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .user_agent(format!("StreamerKit/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();
        let loaded = load_stored_youtube_auth();
        let today = Utc::now().format("%Y-%m-%d").to_string();
        Self {
            http,
            auth: Arc::new(Mutex::new(loaded)),
            last_error: Arc::new(Mutex::new(None)),
            send_timestamps: Arc::new(Mutex::new(VecDeque::with_capacity(32))),
            chat_id_cache: Arc::new(Mutex::new(HashMap::new())),
            quota: Arc::new(Mutex::new(DailyQuotaTracker {
                day_key: today,
                units_used: 0,
            })),
        }
    }

    fn record_quota(&self, units: u32) {
        let today = Utc::now().format("%Y-%m-%d").to_string();
        let mut q = self.quota.lock().unwrap_or_else(|e| e.into_inner());
        if q.day_key != today {
            q.day_key = today;
            q.units_used = 0;
        }
        q.units_used = q.units_used.saturating_add(units);
    }

    fn quota_used(&self) -> u32 {
        let today = Utc::now().format("%Y-%m-%d").to_string();
        let mut q = self.quota.lock().unwrap_or_else(|e| e.into_inner());
        if q.day_key != today {
            q.day_key = today;
            q.units_used = 0;
        }
        q.units_used
    }

    pub fn is_connected(&self) -> bool {
        self.auth.lock().map(|g| g.is_some()).unwrap_or(false)
    }

    pub fn status(&self) -> YouTubeAuthStatus {
        let auth_guard = self.auth.lock().unwrap_or_else(|e| e.into_inner());
        let err = self
            .last_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let used = self.quota_used();
        if let Some(ref a) = *auth_guard {
            YouTubeAuthStatus {
                connected: true,
                client_id: a.client_id.clone(),
                channel_id: a.channel_id.clone(),
                channel_title: a.channel_title.clone(),
                quota_used_today: used,
                quota_daily_limit: DAILY_QUOTA_LIMIT,
                last_error: err,
            }
        } else {
            YouTubeAuthStatus {
                connected: false,
                quota_used_today: used,
                quota_daily_limit: DAILY_QUOTA_LIMIT,
                last_error: err,
                ..Default::default()
            }
        }
    }

    pub fn disconnect(&self) {
        if let Ok(mut g) = self.auth.lock() {
            *g = None;
        }
        if let Ok(mut e) = self.last_error.lock() {
            *e = None;
        }
        if let Ok(mut c) = self.chat_id_cache.lock() {
            c.clear();
        }
        clear_stored_youtube_auth();
    }

    fn set_error(&self, msg: Option<String>) {
        if let Ok(mut e) = self.last_error.lock() {
            *e = msg;
        }
    }

    /// Runs a serverless RFC 8252 Loopback PKCE Google OAuth flow on `127.0.0.1:<ephemeral_port>`.
    /// Opens the user's default browser via `open_browser`, waits up to 180s for the redirect,
    /// verifies the CSRF `state`, exchanges the authorization code, and stores tokens via DPAPI.
    pub async fn connect_loopback_pkce<F>(
        &self,
        client_id: &str,
        client_secret: Option<&str>,
        open_browser: F,
    ) -> Result<YouTubeAuthStatus, String>
    where
        F: FnOnce(&str),
    {
        let cid = client_id.trim();
        let csec = client_secret.unwrap_or("").trim().to_string();
        if !is_valid_google_client_id(cid) {
            return Err(
                "Enter a valid Google OAuth Desktop Client ID (ends with .apps.googleusercontent.com)."
                    .into(),
            );
        }

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("Could not bind local OAuth callback port: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("Failed to read callback port: {e}"))?
            .port();
        let redirect_uri = format!("http://127.0.0.1:{port}/oauth/youtube");

        let code_verifier = generate_random_urlsafe(48);
        let code_challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(sha256_bytes(code_verifier.as_bytes()));
        let expected_state = generate_random_urlsafe(24);

        let auth_url = format!(
            "{GOOGLE_AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&state={}&access_type=offline&prompt=consent",
            url_encode_component(cid),
            url_encode_component(&redirect_uri),
            url_encode_component(YT_SCOPE),
            url_encode_component(&code_challenge),
            url_encode_component(&expected_state),
        );

        open_browser(&auth_url);

        // Wait up to 180 seconds for Google's loopback redirect
        let accept_res = tokio::time::timeout(Duration::from_secs(180), listener.accept())
            .await
            .map_err(|_| "Timed out waiting for Google sign-in in your browser (3 min limit).".to_string())?;
        let (mut stream, _) =
            accept_res.map_err(|e| format!("OAuth callback connection failed: {e}"))?;

        let mut buf = vec![0u8; 4096];
        let n = tokio::time::timeout(Duration::from_secs(10), stream.read(&mut buf))
            .await
            .map_err(|_| "Timed out reading OAuth callback request.".to_string())?
            .map_err(|e| format!("Failed reading OAuth callback: {e}"))?;
        let req_str = String::from_utf8_lossy(&buf[..n]);
        let first_line = req_str.lines().next().unwrap_or("");
        let params = parse_query_params(first_line);

        let send_html = |ok: bool| -> &'static str {
            if ok {
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<!doctype html><html><body style=\"font-family:system-ui;background:#0f121a;color:#e4e4e7;display:flex;align-items:center;justify-content:center;height:100vh;margin:0\"><div style=\"text-align:center;max-width:420px;padding:24px;border:1px solid rgba(255,255,255,0.12);border-radius:14px;background:#171c28\"><h2 style=\"color:#34d399;margin:0 0 8px\">YouTube Connected!</h2><p style=\"font-size:14px;color:#a1a1aa;margin:0\">You can close this browser tab and return to Streamer Kit.</p></div></body></html>"
            } else {
                "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<!doctype html><html><body style=\"font-family:system-ui;background:#0f121a;color:#e4e4e7;display:flex;align-items:center;justify-content:center;height:100vh;margin:0\"><div style=\"text-align:center;max-width:420px;padding:24px;border:1px solid rgba(255,255,255,0.12);border-radius:14px;background:#171c28\"><h2 style=\"color:#fb7185;margin:0 0 8px\">Sign-In Cancelled</h2><p style=\"font-size:14px;color:#a1a1aa;margin:0\">Please return to Streamer Kit and try again.</p></div></body></html>"
            }
        };

        if params.get("error").is_some() {
            let _ = stream.write_all(send_html(false).as_bytes()).await;
            let _ = stream.shutdown().await;
            return Err("Google sign-in was cancelled or denied.".into());
        }

        let got_state = params.get("state").map(|s| s.as_str()).unwrap_or("");
        let code = params.get("code").map(|s| s.as_str()).unwrap_or("");
        if got_state != expected_state || code.is_empty() {
            let _ = stream.write_all(send_html(false).as_bytes()).await;
            let _ = stream.shutdown().await;
            return Err("OAuth state verification failed. Please retry Connect YouTube.".into());
        }

        let _ = stream.write_all(send_html(true).as_bytes()).await;
        let _ = stream.shutdown().await;

        let mut form_fields: Vec<(&str, &str)> = vec![
            ("client_id", cid),
            ("code", code),
            ("code_verifier", &code_verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", &redirect_uri),
        ];
        if !csec.is_empty() {
            form_fields.push(("client_secret", &csec));
        }

        let token_resp = self
            .http
            .post(GOOGLE_TOKEN_URL)
            .form(&form_fields)
            .send()
            .await
            .map_err(|e| format!("Failed exchanging YouTube OAuth code: {e}"))?;

        let status = token_resp.status();
        let token_json: Value = token_resp
            .json()
            .await
            .map_err(|e| format!("Invalid Google token JSON: {e}"))?;

        if !status.is_success() {
            let desc = token_json["error_description"]
                .as_str()
                .or_else(|| token_json["error"].as_str())
                .unwrap_or("Google rejected the OAuth token exchange");
            return Err(format!("YouTube sign-in failed ({status}): {desc}"));
        }

        let access_token = token_json["access_token"]
            .as_str()
            .ok_or("Google token response missing access_token")?
            .to_string();
        let refresh_token = token_json["refresh_token"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let expires_in = token_json["expires_in"].as_i64().unwrap_or(3600);

        // Fetch channel identity (1 quota unit)
        self.record_quota(QUOTA_COST_READ);
        let ch_resp = self
            .http
            .get(format!("{YT_API_BASE}/channels?part=snippet&mine=true"))
            .header("Authorization", format!("Bearer {access_token}"))
            .send()
            .await
            .map_err(|e| format!("Could not read YouTube channel profile: {e}"))?;
        let mut channel_id = String::new();
        let mut channel_title = "YouTube Channel".to_string();
        if ch_resp.status().is_success() {
            if let Ok(ch_json) = ch_resp.json::<Value>().await {
                if let Some(id) = ch_json.pointer("/items/0/id").and_then(|v| v.as_str()) {
                    channel_id = id.to_string();
                }
                if let Some(title) = ch_json
                    .pointer("/items/0/snippet/title")
                    .and_then(|v| v.as_str())
                {
                    if !title.is_empty() {
                        channel_title = title.to_string();
                    }
                }
            }
        }

        let stored = YouTubeStoredAuth {
            client_id: cid.to_string(),
            client_secret: csec,
            access_token,
            refresh_token,
            channel_id,
            channel_title,
            expires_at_unix: Utc::now().timestamp() + expires_in,
        };
        save_stored_youtube_auth(&stored)?;
        if let Ok(mut g) = self.auth.lock() {
            *g = Some(stored);
        }
        self.set_error(None);
        Ok(self.status())
    }

    async fn get_valid_auth(&self) -> Result<YouTubeStoredAuth, String> {
        let current = {
            let g = self.auth.lock().unwrap_or_else(|e| e.into_inner());
            g.clone()
        }
        .ok_or_else(|| "YouTube account is not connected yet.".to_string())?;

        if Utc::now().timestamp() + 180 < current.expires_at_unix {
            return Ok(current);
        }

        if current.refresh_token.is_empty() {
            return Err("YouTube access token expired — click Connect YouTube to sign in again.".into());
        }

        let mut form_fields: Vec<(&str, &str)> = vec![
            ("client_id", current.client_id.as_str()),
            ("grant_type", "refresh_token"),
            ("refresh_token", current.refresh_token.as_str()),
        ];
        if !current.client_secret.is_empty() {
            form_fields.push(("client_secret", current.client_secret.as_str()));
        }

        let resp = self
            .http
            .post(GOOGLE_TOKEN_URL)
            .form(&form_fields)
            .send()
            .await
            .map_err(|e| format!("Failed to refresh YouTube token: {e}"))?;

        if !resp.status().is_success() {
            let msg = "YouTube session expired (Google Testing apps refresh every 7 days) — click Connect YouTube to reconnect.".to_string();
            self.set_error(Some(msg.clone()));
            return Err(msg);
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid YouTube refresh JSON: {e}"))?;
        let new_access = body["access_token"]
            .as_str()
            .ok_or("YouTube refresh missing access_token")?
            .to_string();
        let expires_in = body["expires_in"].as_i64().unwrap_or(3600);

        let updated = YouTubeStoredAuth {
            access_token: new_access,
            expires_at_unix: Utc::now().timestamp() + expires_in,
            ..current
        };
        let _ = save_stored_youtube_auth(&updated);
        if let Ok(mut g) = self.auth.lock() {
            *g = Some(updated.clone());
        }
        self.set_error(None);
        Ok(updated)
    }

    fn try_acquire_send_slot(&self) -> bool {
        let now = Instant::now();
        let mut q = self.send_timestamps.lock().unwrap_or_else(|e| e.into_inner());
        while let Some(&front) = q.front() {
            if now.duration_since(front) >= Duration::from_secs(30) {
                q.pop_front();
            } else {
                break;
            }
        }
        // Conservative cap (8 msgs / 30s) to protect YouTube's 10,000/day free quota during raids
        if q.len() >= 8 {
            return false;
        }
        q.push_back(now);
        true
    }

    /// Lists active/upcoming YouTube broadcasts on the authenticated channel (1 quota unit).
    pub async fn list_active_broadcasts(&self) -> Result<Vec<YouTubeBroadcastInfo>, String> {
        let auth = self.get_valid_auth().await?;
        self.record_quota(QUOTA_COST_READ);
        let resp = self
            .http
            .get(format!(
                "{YT_API_BASE}/liveBroadcasts?part=snippet,status&mine=true&broadcastType=all&maxResults=10"
            ))
            .header("Authorization", format!("Bearer {}", auth.access_token))
            .send()
            .await
            .map_err(|e| format!("Failed to fetch YouTube broadcasts: {e}"))?;

        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("YouTube broadcasts request failed ({st}): {txt}"));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid YouTube broadcasts JSON: {e}"))?;

        let items = body["items"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let status = item
                            .pointer("/status/lifeCycleStatus")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        if matches!(status, "complete" | "revoked") {
                            return None;
                        }
                        Some(YouTubeBroadcastInfo {
                            id: item["id"].as_str().unwrap_or("").to_string(),
                            title: item
                                .pointer("/snippet/title")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                            description: item
                                .pointer("/snippet/description")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                            live_chat_id: item
                                .pointer("/snippet/liveChatId")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                            life_cycle_status: status.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(items)
    }

    /// Updates the title and/or description of a YouTube live broadcast (50 quota units).
    pub async fn update_broadcast_info(
        &self,
        broadcast_id: &str,
        title: &str,
        description: Option<&str>,
    ) -> Result<(), String> {
        let bid = broadcast_id.trim();
        let clean_title: String = title.trim().chars().take(100).collect();
        if bid.is_empty() || clean_title.is_empty() {
            return Err("Select a YouTube broadcast and enter a stream title.".into());
        }
        let auth = self.get_valid_auth().await?;

        // Fetch existing snippet first so we don't accidentally wipe scheduledStartTime / description
        self.record_quota(QUOTA_COST_READ);
        let existing_resp = self
            .http
            .get(format!("{YT_API_BASE}/liveBroadcasts?part=snippet&id={bid}"))
            .header("Authorization", format!("Bearer {}", auth.access_token))
            .send()
            .await
            .map_err(|e| format!("Failed reading YouTube broadcast snippet: {e}"))?;
        let existing_json: Value = existing_resp
            .json()
            .await
            .map_err(|e| format!("Invalid YouTube snippet JSON: {e}"))?;
        let mut snippet = existing_json
            .pointer("/items/0/snippet")
            .cloned()
            .ok_or("YouTube broadcast not found.")?;

        if let Some(obj) = snippet.as_object_mut() {
            obj.insert("title".into(), Value::String(clean_title));
            if let Some(desc) = description {
                obj.insert(
                    "description".into(),
                    Value::String(desc.trim().chars().take(4500).collect()),
                );
            }
        }

        self.record_quota(QUOTA_COST_BROADCAST_UPDATE);
        let resp = self
            .http
            .put(format!("{YT_API_BASE}/liveBroadcasts?part=snippet"))
            .header("Authorization", format!("Bearer {}", auth.access_token))
            .json(&json!({
                "id": bid,
                "snippet": snippet
            }))
            .send()
            .await
            .map_err(|e| format!("Failed updating YouTube broadcast: {e}"))?;

        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("YouTube rejected title update ({st}): {txt}"));
        }
        Ok(())
    }

    /// Resolves and caches the `liveChatId` strictly for the requested platform (`yt-h` or `yt-v`).
    async fn resolve_live_chat_id(
        &self,
        platform_tag: &str,
        configured_url: &str,
    ) -> Result<String, String> {
        let vid_opt = extract_youtube_video_id(configured_url);
        let cache_key = format!(
            "{}:{}",
            platform_tag,
            vid_opt.as_deref().unwrap_or("active")
        );

        if let Ok(c) = self.chat_id_cache.lock() {
            if let Some(hit) = c.get(&cache_key) {
                if hit.fetched_at.elapsed() < Duration::from_secs(300) {
                    return Ok(hit.live_chat_id.clone());
                }
            }
        }

        let auth = self.get_valid_auth().await?;
        let resolved = if let Some(ref vid) = vid_opt {
            self.record_quota(QUOTA_COST_READ);
            let resp = self
                .http
                .get(format!(
                    "{YT_API_BASE}/videos?part=liveStreamingDetails&id={vid}"
                ))
                .header("Authorization", format!("Bearer {}", auth.access_token))
                .send()
                .await
                .map_err(|e| format!("Failed resolving YouTube liveChatId: {e}"))?;
            let body: Value = resp
                .json()
                .await
                .map_err(|e| format!("Invalid YouTube video details JSON: {e}"))?;
            body.pointer("/items/0/liveStreamingDetails/activeLiveChatId")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_default()
        } else {
            // Fallback when user entered `@handle` instead of a direct video URL: query active liveBroadcasts
            let broadcasts = self.list_active_broadcasts().await?;
            let live_only: Vec<YouTubeBroadcastInfo> = broadcasts
                .into_iter()
                .filter(|b| !b.live_chat_id.is_empty())
                .collect();
            if platform_tag == "yt-v" && live_only.len() >= 2 {
                // Prefer a broadcast tagged with Shorts/Vertical if present, otherwise second active stream
                live_only
                    .iter()
                    .find(|b| {
                        let t = b.title.to_lowercase();
                        t.contains("short") || t.contains("vertical")
                    })
                    .or_else(|| live_only.get(1))
                    .map(|b| b.live_chat_id.clone())
                    .unwrap_or_default()
            } else {
                live_only
                    .first()
                    .map(|b| b.live_chat_id.clone())
                    .unwrap_or_default()
            }
        };

        if resolved.is_empty() {
            return Err(format!(
                "No active YouTube Live Chat found for {platform_tag}. Make sure your stream is live."
            ));
        }

        if let Ok(mut c) = self.chat_id_cache.lock() {
            c.insert(
                cache_key,
                CachedChatId {
                    live_chat_id: resolved.clone(),
                    fetched_at: Instant::now(),
                },
            );
        }
        Ok(resolved)
    }

    /// Posts a text reply strictly into the specified YouTube live chat (`yt-h` or `yt-v`).
    pub async fn send_chat_message(
        &self,
        platform_tag: &str,
        configured_url: &str,
        raw_message: &str,
    ) -> Result<(), String> {
        // YouTube liveChatMessages.insert enforces a 200-character limit
        let cleaned = raw_message
            .replace(['\r', '\n'], " ")
            .trim()
            .chars()
            .take(195)
            .collect::<String>();
        if cleaned.is_empty() {
            return Ok(());
        }
        if !self.try_acquire_send_slot() {
            return Err("YouTube reply rate-limit shield active (conserving daily quota).".into());
        }
        if self.quota_used() + QUOTA_COST_CHAT_INSERT > DAILY_QUOTA_LIMIT {
            let msg = "YouTube daily free API quota (10,000 units) reached — resets at midnight PT.".to_string();
            self.set_error(Some(msg.clone()));
            return Err(msg);
        }

        let live_chat_id = self
            .resolve_live_chat_id(platform_tag, configured_url)
            .await?;
        let auth = self.get_valid_auth().await?;
        self.record_quota(QUOTA_COST_CHAT_INSERT);

        let resp = self
            .http
            .post(format!("{YT_API_BASE}/liveChat/messages?part=snippet"))
            .header("Authorization", format!("Bearer {}", auth.access_token))
            .json(&json!({
                "snippet": {
                    "liveChatId": live_chat_id,
                    "type": "textMessageEvent",
                    "textMessageDetails": {
                        "messageText": cleaned
                    }
                }
            }))
            .send()
            .await
            .map_err(|e| format!("Failed sending YouTube chat reply: {e}"))?;

        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            // Invalidate cached liveChatId on 403/404 in case stream restarted
            if st.as_u16() == 403 || st.as_u16() == 404 {
                if let Ok(mut c) = self.chat_id_cache.lock() {
                    c.clear();
                }
            }
            return Err(format!("YouTube rejected chat reply ({st}): {txt}"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_youtube_video_ids_cleanly() {
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=5s"),
            Some("dQw4w9WgXcQ".into())
        );
        assert_eq!(
            extract_youtube_video_id("https://youtube.com/live/AbCdEfGh123?feature=share"),
            Some("AbCdEfGh123".into())
        );
        assert_eq!(
            extract_youtube_video_id("https://youtube.com/shorts/XyZ_1234567"),
            Some("XyZ_1234567".into())
        );
        assert_eq!(extract_youtube_video_id("@mychannel"), None);
    }

    #[test]
    fn validates_google_client_id_format() {
        assert!(is_valid_google_client_id(
            "1234567890-abc123def456.apps.googleusercontent.com"
        ));
        assert!(!is_valid_google_client_id("short"));
        assert!(!is_valid_google_client_id("bad id with spaces"));
    }
}
