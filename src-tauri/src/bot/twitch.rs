//! Serverless Twitch OAuth 2.0 Device Code Flow, Helix API client (Chat, Channel Title/Category,
//! Native Channel Points CRUD & Auto-Refund), and real-time EventSub WebSocket redemption listener.

use super::crypto::{protect_secret, unprotect_secret};
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use tokio_tungstenite::{connect_async, tungstenite::Message};

const TWITCH_DEVICE_URL: &str = "https://id.twitch.tv/oauth2/device";
const TWITCH_TOKEN_URL: &str = "https://id.twitch.tv/oauth2/token";
const TWITCH_VALIDATE_URL: &str = "https://id.twitch.tv/oauth2/validate";
const TWITCH_HELIX_BASE: &str = "https://api.twitch.tv/helix";
const TWITCH_EVENTSUB_WS: &str = "wss://eventsub.wss.twitch.tv/ws?keepalive_timeout_seconds=30";

/// Public scopes requested via Twitch Device Code Flow (broadcaster & bot capabilities).
const TWITCH_SCOPES: &str = "user:write:chat user:bot channel:bot channel:manage:broadcast channel:read:redemptions channel:manage:redemptions";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TwitchStoredAuth {
    pub client_id: String,
    pub access_token: String,
    pub refresh_token: String,
    pub user_id: String,
    pub login: String,
    pub display_name: String,
    pub expires_at_unix: i64,
    #[serde(default)]
    pub scopes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TwitchAuthStatus {
    pub connected: bool,
    pub client_id: String,
    pub user_id: String,
    pub login: String,
    pub display_name: String,
    pub eventsub_connected: bool,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TwitchDeviceAuthStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TwitchChannelInfo {
    pub broadcaster_id: String,
    pub broadcaster_login: String,
    pub broadcaster_name: String,
    pub title: String,
    pub game_id: String,
    pub game_name: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TwitchCategoryOption {
    pub id: String,
    pub name: String,
    pub box_art_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TwitchCustomReward {
    pub id: String,
    pub title: String,
    pub cost: u64,
    pub prompt: String,
    pub is_enabled: bool,
    pub is_paused: bool,
    pub is_user_input_required: bool,
    pub background_color: String,
    #[serde(default)]
    pub global_cooldown_seconds: u64,
    #[serde(default)]
    pub max_per_stream: u64,
    #[serde(default)]
    pub max_per_user_per_stream: u64,
}

#[derive(Debug, Clone)]
pub struct TwitchRedemptionEvent {
    pub redemption_id: String,
    pub reward_id: String,
    pub reward_title: String,
    pub reward_cost: u64,
    pub user_name: String,
    pub user_input: String,
}

fn twitch_auth_path() -> PathBuf {
    crate::settings::resolve_config_path("streamer_kit_twitch_auth.dat")
}

pub fn load_stored_auth() -> Option<TwitchStoredAuth> {
    let raw = std::fs::read_to_string(twitch_auth_path()).ok()?;
    let bytes = unprotect_secret(&raw).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save_stored_auth(auth: &TwitchStoredAuth) -> Result<(), String> {
    let json_bytes = serde_json::to_vec(auth)
        .map_err(|e| format!("Failed to serialize Twitch auth: {e}"))?;
    let protected = protect_secret(&json_bytes)?;
    let path = twitch_auth_path();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let tmp = path.with_file_name(format!(
        "streamer_kit_twitch_auth.dat.tmp.{}",
        std::process::id()
    ));
    std::fs::write(&tmp, protected.as_bytes())
        .map_err(|e| format!("Failed to write encrypted Twitch token file: {e}"))?;
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&path);
        std::fs::rename(&tmp, &path)
            .map_err(|e| format!("Failed to save encrypted Twitch token file: {e}"))?;
    }
    Ok(())
}

pub fn clear_stored_auth() {
    let _ = std::fs::remove_file(twitch_auth_path());
}

pub fn is_valid_twitch_client_id(client_id: &str) -> bool {
    let c = client_id.trim();
    c.len() >= 10
        && c.len() <= 64
        && c.chars().all(|ch| ch.is_ascii_alphanumeric())
}

pub struct TwitchClient {
    http: reqwest::Client,
    auth: Arc<Mutex<Option<TwitchStoredAuth>>>,
    eventsub_connected: Arc<AtomicBool>,
    last_error: Arc<Mutex<Option<String>>>,
    send_timestamps: Arc<Mutex<VecDeque<Instant>>>,
    eventsub_shutdown: Arc<AtomicBool>,
}

impl TwitchClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .user_agent(format!("StreamerKit/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();
        let loaded = load_stored_auth();
        Self {
            http,
            auth: Arc::new(Mutex::new(loaded)),
            eventsub_connected: Arc::new(AtomicBool::new(false)),
            last_error: Arc::new(Mutex::new(None)),
            send_timestamps: Arc::new(Mutex::new(VecDeque::with_capacity(64))),
            eventsub_shutdown: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn status(&self) -> TwitchAuthStatus {
        let auth_guard = self.auth.lock().unwrap_or_else(|e| e.into_inner());
        let err = self
            .last_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(ref a) = *auth_guard {
            TwitchAuthStatus {
                connected: true,
                client_id: a.client_id.clone(),
                user_id: a.user_id.clone(),
                login: a.login.clone(),
                display_name: a.display_name.clone(),
                eventsub_connected: self.eventsub_connected.load(Ordering::Relaxed),
                last_error: err,
            }
        } else {
            TwitchAuthStatus {
                connected: false,
                last_error: err,
                ..Default::default()
            }
        }
    }

    pub fn is_connected(&self) -> bool {
        self.auth
            .lock()
            .map(|g| g.is_some())
            .unwrap_or(false)
    }

    pub fn disconnect(&self) {
        self.eventsub_shutdown.store(true, Ordering::SeqCst);
        self.eventsub_connected.store(false, Ordering::SeqCst);
        if let Ok(mut g) = self.auth.lock() {
            *g = None;
        }
        if let Ok(mut e) = self.last_error.lock() {
            *e = None;
        }
        clear_stored_auth();
    }

    pub fn stop_eventsub(&self) {
        self.eventsub_shutdown.store(true, Ordering::SeqCst);
        self.eventsub_connected.store(false, Ordering::SeqCst);
    }

    /// Step 1 of serverless Twitch Device Code Flow (uses only public Client ID — no client secret).
    pub async fn start_device_auth(&self, client_id: &str) -> Result<TwitchDeviceAuthStart, String> {
        let cid = client_id.trim();
        if !is_valid_twitch_client_id(cid) {
            return Err(
                "Enter a valid Twitch Client ID (10–64 alphanumeric characters from dev.twitch.tv/console)."
                    .into(),
            );
        }

        let resp = self
            .http
            .post(TWITCH_DEVICE_URL)
            .form(&[("client_id", cid), ("scopes", TWITCH_SCOPES)])
            .send()
            .await
            .map_err(|e| format!("Could not reach Twitch Device Auth: {e}"))?;

        let status = resp.status();
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid Twitch Device Auth JSON: {e}"))?;

        if !status.is_success() {
            let msg = body
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("Twitch rejected the Client ID");
            return Err(format!("Twitch Device Auth failed ({status}): {msg}"));
        }

        Ok(TwitchDeviceAuthStart {
            device_code: body["device_code"].as_str().unwrap_or("").to_string(),
            user_code: body["user_code"].as_str().unwrap_or("").to_string(),
            verification_uri: body["verification_uri"]
                .as_str()
                .unwrap_or("https://www.twitch.tv/activate")
                .to_string(),
            expires_in: body["expires_in"].as_u64().unwrap_or(1800),
            interval: body["interval"].as_u64().unwrap_or(5).clamp(2, 15),
        })
    }

    /// Step 2 of Twitch Device Code Flow — call periodically until user authorizes in browser.
    /// Returns `Ok(Some(status))` when connected, `Ok(None)` while still pending.
    pub async fn poll_device_auth(
        &self,
        client_id: &str,
        device_code: &str,
    ) -> Result<Option<TwitchAuthStatus>, String> {
        let cid = client_id.trim();
        let dcode = device_code.trim();
        if !is_valid_twitch_client_id(cid) || dcode.is_empty() {
            return Err("Invalid Twitch device authorization state.".into());
        }

        let resp = self
            .http
            .post(TWITCH_TOKEN_URL)
            .form(&[
                ("client_id", cid),
                ("scopes", TWITCH_SCOPES),
                ("device_code", dcode),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ])
            .send()
            .await
            .map_err(|e| format!("Twitch token poll failed: {e}"))?;

        let status = resp.status();
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid Twitch token JSON: {e}"))?;

        if !status.is_success() {
            let msg = body
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if msg.eq_ignore_ascii_case("authorization_pending")
                || msg.eq_ignore_ascii_case("slow_down")
            {
                return Ok(None);
            }
            return Err(format!(
                "Twitch authorization failed: {}",
                if msg.is_empty() { "expired or declined" } else { msg }
            ));
        }

        let access_token = body["access_token"]
            .as_str()
            .ok_or("Twitch token response missing access_token")?
            .to_string();
        let refresh_token = body["refresh_token"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let expires_in = body["expires_in"].as_i64().unwrap_or(14400);
        let scopes: Vec<String> = body["scope"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();

        // Validate token to retrieve user_id & login
        let val_resp = self
            .http
            .get(TWITCH_VALIDATE_URL)
            .header("Authorization", format!("OAuth {access_token}"))
            .send()
            .await
            .map_err(|e| format!("Could not validate Twitch token: {e}"))?;
        if !val_resp.status().is_success() {
            return Err("Twitch returned a token that failed validation.".into());
        }
        let val_json: Value = val_resp
            .json()
            .await
            .map_err(|e| format!("Invalid Twitch validate response: {e}"))?;
        let user_id = val_json["user_id"]
            .as_str()
            .ok_or("Twitch validate missing user_id")?
            .to_string();
        let login = val_json["login"]
            .as_str()
            .unwrap_or("")
            .to_string();

        // Fetch display_name via Helix /users
        let mut display_name = login.clone();
        if let Ok(u_resp) = self
            .http
            .get(format!("{TWITCH_HELIX_BASE}/users?id={user_id}"))
            .header("Client-Id", cid)
            .header("Authorization", format!("Bearer {access_token}"))
            .send()
            .await
        {
            if let Ok(u_json) = u_resp.json::<Value>().await {
                if let Some(dn) = u_json.pointer("/data/0/display_name").and_then(|v| v.as_str()) {
                    if !dn.is_empty() {
                        display_name = dn.to_string();
                    }
                }
            }
        }

        let stored = TwitchStoredAuth {
            client_id: cid.to_string(),
            access_token,
            refresh_token,
            user_id,
            login,
            display_name,
            expires_at_unix: Utc::now().timestamp() + expires_in,
            scopes,
        };
        save_stored_auth(&stored)?;
        if let Ok(mut g) = self.auth.lock() {
            *g = Some(stored);
        }
        if let Ok(mut e) = self.last_error.lock() {
            *e = None;
        }
        Ok(Some(self.status()))
    }

    async fn get_valid_auth(&self) -> Result<TwitchStoredAuth, String> {
        let current = {
            let g = self.auth.lock().unwrap_or_else(|e| e.into_inner());
            g.clone()
        }
        .ok_or_else(|| "Twitch account is not connected yet.".to_string())?;

        // Refresh proactively if within 5 minutes of expiry
        if Utc::now().timestamp() + 300 < current.expires_at_unix {
            return Ok(current);
        }

        if current.refresh_token.is_empty() {
            return Ok(current);
        }

        let resp = self
            .http
            .post(TWITCH_TOKEN_URL)
            .form(&[
                ("client_id", current.client_id.as_str()),
                ("grant_type", "refresh_token"),
                ("refresh_token", current.refresh_token.as_str()),
            ])
            .send()
            .await
            .map_err(|e| format!("Failed to refresh Twitch token: {e}"))?;

        if !resp.status().is_success() {
            return Err("Twitch session expired — please reconnect in Bot → Stream Control.".into());
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid Twitch refresh JSON: {e}"))?;
        let new_access = body["access_token"]
            .as_str()
            .ok_or("Twitch refresh missing access_token")?
            .to_string();
        let new_refresh = body["refresh_token"]
            .as_str()
            .unwrap_or(&current.refresh_token)
            .to_string();
        let expires_in = body["expires_in"].as_i64().unwrap_or(14400);

        let updated = TwitchStoredAuth {
            access_token: new_access,
            refresh_token: new_refresh,
            expires_at_unix: Utc::now().timestamp() + expires_in,
            ..current
        };
        let _ = save_stored_auth(&updated);
        if let Ok(mut g) = self.auth.lock() {
            *g = Some(updated.clone());
        }
        Ok(updated)
    }

    /// Outbound token-bucket rate limiter (max 18 msgs / 30s) so raids can never chat-lock the account.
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
        if q.len() >= 18 {
            return false;
        }
        q.push_back(now);
        true
    }

    /// Sends a chat message to the authenticated broadcaster's Twitch channel via Helix API.
    pub async fn send_chat_message(&self, raw_message: &str) -> Result<(), String> {
        let cleaned = raw_message
            .replace(['\r', '\n'], " ")
            .trim()
            .chars()
            .take(490)
            .collect::<String>();
        if cleaned.is_empty() {
            return Ok(());
        }
        if !self.try_acquire_send_slot() {
            return Err("Twitch outbound chat rate-limit shield active (waiting a few seconds).".into());
        }

        let auth = self.get_valid_auth().await?;
        let resp = self
            .http
            .post(format!("{TWITCH_HELIX_BASE}/chat/messages"))
            .header("Client-Id", &auth.client_id)
            .header("Authorization", format!("Bearer {}", auth.access_token))
            .json(&json!({
                "broadcaster_id": auth.user_id,
                "sender_id": auth.user_id,
                "message": cleaned
            }))
            .send()
            .await
            .map_err(|e| format!("Failed to send Twitch chat message: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Twitch chat send rejected ({status}): {txt}"));
        }
        Ok(())
    }

    pub async fn get_channel_info(&self) -> Result<TwitchChannelInfo, String> {
        let auth = self.get_valid_auth().await?;
        let resp = self
            .http
            .get(format!(
                "{TWITCH_HELIX_BASE}/channels?broadcaster_id={}",
                auth.user_id
            ))
            .header("Client-Id", &auth.client_id)
            .header("Authorization", format!("Bearer {}", auth.access_token))
            .send()
            .await
            .map_err(|e| format!("Failed to fetch Twitch channel info: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!("Twitch channel info failed ({}).", resp.status()));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid channel info JSON: {e}"))?;
        let row = body
            .pointer("/data/0")
            .ok_or("No Twitch channel record returned")?;
        Ok(TwitchChannelInfo {
            broadcaster_id: row["broadcaster_id"].as_str().unwrap_or("").to_string(),
            broadcaster_login: row["broadcaster_login"].as_str().unwrap_or("").to_string(),
            broadcaster_name: row["broadcaster_name"].as_str().unwrap_or("").to_string(),
            title: row["title"].as_str().unwrap_or("").to_string(),
            game_id: row["game_id"].as_str().unwrap_or("").to_string(),
            game_name: row["game_name"].as_str().unwrap_or("").to_string(),
            tags: row["tags"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
        })
    }

    pub async fn search_categories(&self, query: &str) -> Result<Vec<TwitchCategoryOption>, String> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let auth = self.get_valid_auth().await?;
        let resp = self
            .http
            .get(format!("{TWITCH_HELIX_BASE}/search/categories"))
            .query(&[("query", q), ("first", "12")])
            .header("Client-Id", &auth.client_id)
            .header("Authorization", format!("Bearer {}", auth.access_token))
            .send()
            .await
            .map_err(|e| format!("Failed to search Twitch categories: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!("Twitch category search failed ({}).", resp.status()));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid category JSON: {e}"))?;
        let out = body["data"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .map(|item| TwitchCategoryOption {
                        id: item["id"].as_str().unwrap_or("").to_string(),
                        name: item["name"].as_str().unwrap_or("").to_string(),
                        box_art_url: item["box_art_url"].as_str().unwrap_or("").to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(out)
    }

    pub async fn update_channel_info(
        &self,
        title: Option<&str>,
        game_id: Option<&str>,
    ) -> Result<(), String> {
        let auth = self.get_valid_auth().await?;
        let mut payload = serde_json::Map::new();
        if let Some(t) = title {
            let trimmed = t.trim();
            if !trimmed.is_empty() {
                payload.insert(
                    "title".into(),
                    Value::String(trimmed.chars().take(140).collect()),
                );
            }
        }
        if let Some(g) = game_id {
            let trimmed = g.trim();
            if !trimmed.is_empty() {
                payload.insert("game_id".into(), Value::String(trimmed.to_string()));
            }
        }
        if payload.is_empty() {
            return Err("Provide a stream title or category to update.".into());
        }

        let resp = self
            .http
            .patch(format!(
                "{TWITCH_HELIX_BASE}/channels?broadcaster_id={}",
                auth.user_id
            ))
            .header("Client-Id", &auth.client_id)
            .header("Authorization", format!("Bearer {}", auth.access_token))
            .json(&Value::Object(payload))
            .send()
            .await
            .map_err(|e| format!("Failed to update Twitch channel info: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Twitch rejected channel update ({status}): {txt}"));
        }
        Ok(())
    }

    pub async fn list_custom_rewards(&self) -> Result<Vec<TwitchCustomReward>, String> {
        let auth = self.get_valid_auth().await?;
        let resp = self
            .http
            .get(format!(
                "{TWITCH_HELIX_BASE}/channel_points/custom_rewards?broadcaster_id={}",
                auth.user_id
            ))
            .header("Client-Id", &auth.client_id)
            .header("Authorization", format!("Bearer {}", auth.access_token))
            .send()
            .await
            .map_err(|e| format!("Failed to list Twitch Channel Points rewards: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            if status.as_u16() == 403 || status.as_u16() == 404 {
                return Err(
                    "Twitch Channel Points API requires Affiliate or Partner status (use built-in Loyalty Points !redeem for all channels)."
                        .into(),
                );
            }
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Twitch rewards fetch failed ({status}): {txt}"));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid Twitch rewards JSON: {e}"))?;
        let out = body["data"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .map(|r| TwitchCustomReward {
                        id: r["id"].as_str().unwrap_or("").to_string(),
                        title: r["title"].as_str().unwrap_or("").to_string(),
                        cost: r["cost"].as_u64().unwrap_or(100),
                        prompt: r["prompt"].as_str().unwrap_or("").to_string(),
                        is_enabled: r["is_enabled"].as_bool().unwrap_or(true),
                        is_paused: r["is_paused"].as_bool().unwrap_or(false),
                        is_user_input_required: r["is_user_input_required"].as_bool().unwrap_or(false),
                        background_color: r["background_color"]
                            .as_str()
                            .unwrap_or("#6366F1")
                            .to_string(),
                        global_cooldown_seconds: if r
                            .pointer("/global_cooldown_setting/is_enabled")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false)
                        {
                            r.pointer("/global_cooldown_setting/global_cooldown_seconds")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0)
                        } else {
                            0
                        },
                        max_per_stream: if r
                            .pointer("/max_per_stream_setting/is_enabled")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false)
                        {
                            r.pointer("/max_per_stream_setting/max_per_stream")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0)
                        } else {
                            0
                        },
                        max_per_user_per_stream: if r
                            .pointer("/max_per_user_per_stream_setting/is_enabled")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false)
                        {
                            r.pointer("/max_per_user_per_stream_setting/max_per_user_per_stream")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0)
                        } else {
                            0
                        },
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_or_update_custom_reward(
        &self,
        existing_twitch_id: Option<&str>,
        title: &str,
        cost: u64,
        prompt: &str,
        enabled: bool,
        is_paused: bool,
        require_input: bool,
        cooldown_secs: u64,
        max_per_stream: u64,
        max_per_user_per_stream: u64,
        background_color: &str,
    ) -> Result<TwitchCustomReward, String> {
        let auth = self.get_valid_auth().await?;
        let safe_title: String = title.trim().chars().take(45).collect();
        if safe_title.is_empty() {
            return Err("Reward title cannot be empty.".into());
        }
        let safe_cost = cost.max(1);
        let safe_color = if background_color.starts_with('#') && background_color.len() == 7 {
            background_color.to_string()
        } else {
            "#6366F1".to_string()
        };

        let mut body_obj = serde_json::Map::new();
        body_obj.insert("title".into(), Value::String(safe_title.clone()));
        body_obj.insert("cost".into(), json!(safe_cost));
        body_obj.insert(
            "prompt".into(),
            Value::String(prompt.trim().chars().take(200).collect()),
        );
        body_obj.insert("is_enabled".into(), json!(enabled));
        body_obj.insert("is_user_input_required".into(), json!(require_input));
        body_obj.insert("background_color".into(), Value::String(safe_color.clone()));
        body_obj.insert("is_global_cooldown_enabled".into(), json!(cooldown_secs > 0));
        body_obj.insert(
            "global_cooldown_seconds".into(),
            json!(cooldown_secs.min(86400)),
        );
        body_obj.insert("is_max_per_stream_enabled".into(), json!(max_per_stream > 0));
        body_obj.insert("max_per_stream".into(), json!(max_per_stream.min(100_000)));
        body_obj.insert(
            "is_max_per_user_per_stream_enabled".into(),
            json!(max_per_user_per_stream > 0),
        );
        body_obj.insert(
            "max_per_user_per_stream".into(),
            json!(max_per_user_per_stream.min(100_000)),
        );
        body_obj.insert("should_redemptions_skip_request_queue".into(), json!(false));

        let resp = if let Some(tid) = existing_twitch_id.filter(|s| !s.trim().is_empty()) {
            // Twitch only accepts `is_paused` on PATCH (update), not POST (create)
            body_obj.insert("is_paused".into(), json!(is_paused));
            self.http
                .patch(format!(
                    "{TWITCH_HELIX_BASE}/channel_points/custom_rewards?broadcaster_id={}&id={}",
                    auth.user_id, tid
                ))
                .header("Client-Id", &auth.client_id)
                .header("Authorization", format!("Bearer {}", auth.access_token))
                .json(&Value::Object(body_obj))
                .send()
                .await
                .map_err(|e| format!("Failed to update Twitch Channel Point reward: {e}"))?
        } else {
            self.http
                .post(format!(
                    "{TWITCH_HELIX_BASE}/channel_points/custom_rewards?broadcaster_id={}",
                    auth.user_id
                ))
                .header("Client-Id", &auth.client_id)
                .header("Authorization", format!("Bearer {}", auth.access_token))
                .json(&Value::Object(body_obj))
                .send()
                .await
                .map_err(|e| format!("Failed to create Twitch Channel Point reward: {e}"))?
        };

        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            if status.as_u16() == 403 || status.as_u16() == 404 {
                return Err(
                    "Twitch rejected this Channel Point sync (requires Affiliate/Partner status and Streamer Kit ownership of the reward)."
                        .into(),
                );
            }
            return Err(format!("Twitch reward sync failed ({status}): {txt}"));
        }

        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid reward sync JSON: {e}"))?;
        let r = body
            .pointer("/data/0")
            .ok_or("Twitch returned empty reward data")?;
        Ok(TwitchCustomReward {
            id: r["id"].as_str().unwrap_or("").to_string(),
            title: r["title"].as_str().unwrap_or(&safe_title).to_string(),
            cost: r["cost"].as_u64().unwrap_or(safe_cost),
            prompt: r["prompt"].as_str().unwrap_or("").to_string(),
            is_enabled: r["is_enabled"].as_bool().unwrap_or(enabled),
            is_paused: r["is_paused"].as_bool().unwrap_or(is_paused),
            is_user_input_required: r["is_user_input_required"].as_bool().unwrap_or(require_input),
            background_color: r["background_color"]
                .as_str()
                .unwrap_or(&safe_color)
                .to_string(),
            global_cooldown_seconds: cooldown_secs,
            max_per_stream,
            max_per_user_per_stream,
        })
    }

    pub async fn delete_custom_reward(&self, twitch_reward_id: &str) -> Result<(), String> {
        let tid = twitch_reward_id.trim();
        if tid.is_empty() {
            return Ok(());
        }
        let auth = self.get_valid_auth().await?;
        let resp = self
            .http
            .delete(format!(
                "{TWITCH_HELIX_BASE}/channel_points/custom_rewards?broadcaster_id={}&id={}",
                auth.user_id, tid
            ))
            .header("Client-Id", &auth.client_id)
            .header("Authorization", format!("Bearer {}", auth.access_token))
            .send()
            .await
            .map_err(|e| format!("Failed to delete Twitch reward: {e}"))?;
        if !resp.status().is_success() && resp.status().as_u16() != 404 {
            return Err(format!("Twitch delete reward failed ({}).", resp.status()));
        }
        Ok(())
    }

    /// Marks a Channel Point redemption as FULFILLED or CANCELED (auto-refunds points on failure).
    pub async fn update_redemption_status(
        &self,
        reward_id: &str,
        redemption_id: &str,
        fulfilled: bool,
    ) -> Result<(), String> {
        let auth = self.get_valid_auth().await?;
        let status_str = if fulfilled { "FULFILLED" } else { "CANCELED" };
        let resp = self
            .http
            .patch(format!(
                "{TWITCH_HELIX_BASE}/channel_points/custom_rewards/redemptions?broadcaster_id={}&reward_id={}&id={}",
                auth.user_id, reward_id, redemption_id
            ))
            .header("Client-Id", &auth.client_id)
            .header("Authorization", format!("Bearer {}", auth.access_token))
            .json(&json!({ "status": status_str }))
            .send()
            .await
            .map_err(|e| format!("Failed to update Twitch redemption status: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!(
                "Could not mark Twitch redemption {status_str} (HTTP {}).",
                resp.status()
            ));
        }
        Ok(())
    }

    /// Connects to Twitch EventSub WebSocket and emits real-time Channel Point redemptions
    /// into `on_redemption` with zero public webhook server required.
    pub async fn run_eventsub_loop<F>(self: Arc<Self>, mut on_redemption: F)
    where
        F: FnMut(TwitchRedemptionEvent) + Send + 'static,
    {
        self.eventsub_shutdown.store(false, Ordering::SeqCst);
        let mut connect_url = TWITCH_EVENTSUB_WS.to_string();
        let mut backoff_secs: u64 = 3;

        while !self.eventsub_shutdown.load(Ordering::Relaxed) {
            let auth = match self.get_valid_auth().await {
                Ok(a) => a,
                Err(_) => {
                    self.eventsub_connected.store(false, Ordering::Relaxed);
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    continue;
                }
            };

            let ws_res = tokio::time::timeout(Duration::from_secs(12), connect_async(&connect_url)).await;
            let Ok(Ok((mut ws, _))) = ws_res else {
                self.eventsub_connected.store(false, Ordering::Relaxed);
                connect_url = TWITCH_EVENTSUB_WS.to_string();
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                backoff_secs = (backoff_secs * 2).min(30);
                continue;
            };

            let mut keepalive_secs: u64 = 45;
            let mut reconnect_target: Option<String> = None;

            loop {
                if self.eventsub_shutdown.load(Ordering::Relaxed) {
                    let _ = ws.close(None).await;
                    break;
                }

                let next_msg = tokio::time::timeout(
                    Duration::from_secs(keepalive_secs + 15),
                    ws.next(),
                )
                .await;

                let msg = match next_msg {
                    Ok(Some(Ok(m))) => m,
                    _ => break,
                };

                match msg {
                    Message::Ping(p) => {
                        let _ = ws.send(Message::Pong(p)).await;
                    }
                    Message::Close(_) => break,
                    Message::Text(txt) => {
                        let Ok(val) = serde_json::from_str::<Value>(&txt) else {
                            continue;
                        };
                        let msg_type = val
                            .pointer("/metadata/message_type")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");

                        match msg_type {
                            "session_welcome" => {
                                let session_id = val
                                    .pointer("/payload/session/id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                keepalive_secs = val
                                    .pointer("/payload/session/keepalive_timeout_seconds")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(30)
                                    .clamp(10, 120);

                                if !session_id.is_empty() {
                                    let sub_res = self
                                        .http
                                        .post(format!("{TWITCH_HELIX_BASE}/eventsub/subscriptions"))
                                        .header("Client-Id", &auth.client_id)
                                        .header("Authorization", format!("Bearer {}", auth.access_token))
                                        .json(&json!({
                                            "type": "channel.channel_points_custom_reward_redemption.add",
                                            "version": "1",
                                            "condition": { "broadcaster_user_id": auth.user_id },
                                            "transport": {
                                                "method": "websocket",
                                                "session_id": session_id
                                            }
                                        }))
                                        .send()
                                        .await;

                                    match sub_res {
                                        Ok(r) if r.status().is_success() => {
                                            backoff_secs = 3;
                                            self.eventsub_connected.store(true, Ordering::SeqCst);
                                            if let Ok(mut e) = self.last_error.lock() {
                                                *e = None;
                                            }
                                        }
                                        Ok(r) => {
                                            let st = r.status();
                                            self.eventsub_connected.store(false, Ordering::SeqCst);
                                            if let Ok(mut e) = self.last_error.lock() {
                                                *e = Some(format!(
                                                    "Twitch EventSub subscription returned HTTP {st} (Channel Points require Affiliate/Partner)."
                                                ));
                                            }
                                        }
                                        Err(err) => {
                                            self.eventsub_connected.store(false, Ordering::SeqCst);
                                            if let Ok(mut e) = self.last_error.lock() {
                                                *e = Some(format!("EventSub subscribe error: {err}"));
                                            }
                                        }
                                    }
                                }
                            }
                            "session_reconnect" => {
                                if let Some(u) = val
                                    .pointer("/payload/session/reconnect_url")
                                    .and_then(|v| v.as_str())
                                {
                                    if u.starts_with("wss://") {
                                        reconnect_target = Some(u.to_string());
                                        break;
                                    }
                                }
                            }
                            "notification" => {
                                let sub_type = val
                                    .pointer("/metadata/subscription_type")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                if sub_type == "channel.channel_points_custom_reward_redemption.add" {
                                    if let Some(ev) = val.pointer("/payload/event") {
                                        let item = TwitchRedemptionEvent {
                                            redemption_id: ev["id"].as_str().unwrap_or("").to_string(),
                                            reward_id: ev
                                                .pointer("/reward/id")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("")
                                                .to_string(),
                                            reward_title: ev
                                                .pointer("/reward/title")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("Reward")
                                                .to_string(),
                                            reward_cost: ev
                                                .pointer("/reward/cost")
                                                .and_then(|v| v.as_u64())
                                                .unwrap_or(0),
                                            user_name: ev["user_name"]
                                                .as_str()
                                                .or_else(|| ev["user_login"].as_str())
                                                .unwrap_or("Viewer")
                                                .to_string(),
                                            user_input: ev["user_input"]
                                                .as_str()
                                                .unwrap_or("")
                                                .to_string(),
                                        };
                                        on_redemption(item);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }

            self.eventsub_connected.store(false, Ordering::SeqCst);
            if let Some(next_url) = reconnect_target {
                connect_url = next_url;
            } else {
                connect_url = TWITCH_EVENTSUB_WS.to_string();
                if !self.eventsub_shutdown.load(Ordering::Relaxed) {
                    tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                    backoff_secs = (backoff_secs * 2).min(30);
                }
            }
        }
    }
}
