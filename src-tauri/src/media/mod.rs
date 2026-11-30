use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NowPlayingInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source_app: String,
    pub platform: String, // "spotify", "ytmusic", "other"
    pub is_playing: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub thumbnail_data_url: Option<String>,
}

impl Default for NowPlayingInfo {
    fn default() -> Self {
        Self {
            title: "Nothing Playing".into(),
            artist: "Play Spotify or YouTube Music".into(),
            album: String::new(),
            source_app: String::new(),
            platform: "other".into(),
            is_playing: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            thumbnail_data_url: None,
        }
    }
}

fn default_filter_mode() -> String {
    "all".into()
}
fn default_theme() -> String {
    "glass".into()
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MediaConfig {
    #[serde(default = "default_filter_mode")]
    pub filter_mode: String, // "all" | "music_only" | "spotify" | "ytmusic"
    #[serde(default = "default_theme")]
    pub theme: String, // "glass" | "pill" | "vinyl"
    #[serde(default)]
    pub hide_when_paused: bool,
    #[serde(default = "default_true")]
    pub show_progress: bool,
    #[serde(default = "default_true")]
    pub show_platform_badge: bool,
}

impl Default for MediaConfig {
    fn default() -> Self {
        Self {
            filter_mode: "all".into(),
            theme: "glass".into(),
            hide_when_paused: false,
            show_progress: true,
            show_platform_badge: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaOverlayPayload {
    pub info: NowPlayingInfo,
    pub config: MediaConfig,
}

fn media_config_path() -> PathBuf {
    crate::settings::resolve_config_path("streamer_kit_media.json")
}

pub struct MediaMonitor {
    pub current: Arc<Mutex<NowPlayingInfo>>,
    pub tx: broadcast::Sender<NowPlayingInfo>,
    pub overlay_tx: broadcast::Sender<MediaOverlayPayload>,
    pub config: Arc<Mutex<MediaConfig>>,
}

impl MediaMonitor {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(32);
        let (overlay_tx, _) = broadcast::channel(32);
        let loaded_cfg = fs::read_to_string(media_config_path())
            .ok()
            .and_then(|s| serde_json::from_str::<MediaConfig>(&s).ok())
            .unwrap_or_default();

        Self {
            current: Arc::new(Mutex::new(NowPlayingInfo::default())),
            tx,
            overlay_tx,
            config: Arc::new(Mutex::new(loaded_cfg)),
        }
    }

    pub fn get_config(&self) -> MediaConfig {
        self.config.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn update_config(&self, next: MediaConfig) -> MediaConfig {
        if let Ok(mut g) = self.config.lock() {
            *g = next.clone();
        }
        if let Ok(json) = serde_json::to_string_pretty(&next) {
            let _ = fs::write(media_config_path(), json);
        }
        let _ = self.overlay_tx.send(MediaOverlayPayload {
            info: self.get_current(),
            config: next.clone(),
        });
        next
    }

    pub fn set_filter_mode(&self, mode: String) {
        let mut cfg = self.get_config();
        cfg.filter_mode = mode;
        self.update_config(cfg);
    }

    pub fn get_current(&self) -> NowPlayingInfo {
        self.current.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn get_overlay_payload(&self) -> MediaOverlayPayload {
        MediaOverlayPayload {
            info: self.get_current(),
            config: self.get_config(),
        }
    }

    pub fn start_polling(&self) {
        let current = self.current.clone();
        let tx = self.tx.clone();
        let overlay_tx = self.overlay_tx.clone();
        let config = self.config.clone();

        std::thread::spawn(move || {
            let mut last_key = String::new();
            let mut cached_thumb: Option<String> = None;

            loop {
                let cfg = config.lock().map(|g| g.clone()).unwrap_or_default();
                if let Some(mut info) = poll_gsmtc(&cfg.filter_mode, &last_key, &cached_thumb) {
                    let key = format!("{}|{}|{}", info.source_app, info.title, info.artist);
                    if key != last_key {
                        last_key = key;
                        cached_thumb = info.thumbnail_data_url.clone();
                    } else if info.thumbnail_data_url.is_none() {
                        info.thumbnail_data_url = cached_thumb.clone();
                    }

                    let changed = if let Ok(mut cur) = current.lock() {
                        let c = *cur != info;
                        *cur = info.clone();
                        c
                    } else {
                        false
                    };
                    if changed {
                        let _ = tx.send(info.clone());
                        let _ = overlay_tx.send(MediaOverlayPayload {
                            info,
                            config: cfg,
                        });
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(800));
            }
        });
    }
}

fn classify_platform(app_id: &str) -> String {
    let lower = app_id.to_lowercase();
    if lower.contains("spotify") {
        "spotify".into()
    } else if lower.contains("music.youtube")
        || lower.contains("ytmusic")
        || lower.contains("youtube music")
        || lower.contains("chrome")
        || lower.contains("msedge")
        || lower.contains("brave")
        || lower.contains("firefox")
    {
        "ytmusic".into()
    } else {
        "other".into()
    }
}

#[cfg(windows)]
fn poll_gsmtc(
    filter_mode: &str,
    last_key: &str,
    cached_thumb: &Option<String>,
) -> Option<NowPlayingInfo> {
    use base64::Engine;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };
    use windows::Storage::Streams::DataReader;

    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()?
        .get()
        .ok()?;

    let sessions = manager.GetSessions().ok()?;
    let mut chosen = None;

    for i in 0..sessions.Size().ok()? {
        let Ok(s) = sessions.GetAt(i) else { continue };
        let app_id = s
            .SourceAppUserModelId()
            .map(|h| h.to_string())
            .unwrap_or_default();
        let platform = classify_platform(&app_id);

        let matches_filter = match filter_mode {
            "spotify" => platform == "spotify",
            "ytmusic" => platform == "ytmusic",
            "music_only" => platform == "spotify" || platform == "ytmusic",
            _ => true,
        };
        if !matches_filter {
            continue;
        }

        let is_playing = s
            .GetPlaybackInfo()
            .and_then(|pi| pi.PlaybackStatus())
            .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
            .unwrap_or(false);

        if is_playing {
            chosen = Some((s, app_id, platform, true));
            break;
        }
        if chosen.is_none() {
            chosen = Some((s, app_id, platform, false));
        }
    }

    let (session, app_id, platform, is_playing) = match chosen {
        Some(c) => c,
        None => return Some(NowPlayingInfo::default()),
    };

    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title = props.Title().map(|h| h.to_string()).unwrap_or_default();
    let artist = props.Artist().map(|h| h.to_string()).unwrap_or_default();
    let album = props.AlbumTitle().map(|h| h.to_string()).unwrap_or_default();

    let (position_secs, duration_secs) = session
        .GetTimelineProperties()
        .map(|tl| {
            let pos = tl
                .Position()
                .map(|d| d.Duration as f64 / 10_000_000.0)
                .unwrap_or(0.0);
            let end = tl
                .EndTime()
                .map(|d| d.Duration as f64 / 10_000_000.0)
                .unwrap_or(0.0);
            (pos.max(0.0), end.max(0.0))
        })
        .unwrap_or((0.0, 0.0));

    let key = format!("{app_id}|{title}|{artist}");
    let thumbnail_data_url = if key == last_key && cached_thumb.is_some() {
        cached_thumb.clone()
    } else if let Ok(thumb_ref) = props.Thumbnail() {
        thumb_ref
            .OpenReadAsync()
            .ok()
            .and_then(|op| op.get().ok())
            .and_then(|stream| {
                let size = stream.Size().ok()? as u32;
                if size == 0 || size > 5_000_000 {
                    return None;
                }
                let content_type = stream
                    .ContentType()
                    .map(|h| h.to_string())
                    .unwrap_or_else(|_| "image/png".into());
                let reader = DataReader::CreateDataReader(&stream).ok()?;
                reader.LoadAsync(size).ok()?.get().ok()?;
                let mut bytes = vec![0u8; size as usize];
                reader.ReadBytes(&mut bytes).ok()?;
                let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                Some(format!("data:{content_type};base64,{b64}"))
            })
    } else {
        None
    };

    Some(NowPlayingInfo {
        title: if title.is_empty() {
            "Unknown Track".into()
        } else {
            title
        },
        artist,
        album,
        source_app: app_id,
        platform,
        is_playing,
        position_secs,
        duration_secs,
        thumbnail_data_url,
    })
}

#[cfg(not(windows))]
fn poll_gsmtc(
    _filter_mode: &str,
    _last_key: &str,
    _cached_thumb: &Option<String>,
) -> Option<NowPlayingInfo> {
    Some(NowPlayingInfo::default())
}
