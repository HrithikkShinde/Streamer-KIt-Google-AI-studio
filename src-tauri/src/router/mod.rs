pub mod cable;
pub mod loopback;
pub mod obs;

use crate::mic::MicEngine;
use cable::OutputCableOption;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use loopback::ProcessAudioTap;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering},
    Arc, Mutex,
};
use tokio::sync::broadcast;

pub const STRIP_IDS: [&str; 4] = ["game", "voice", "music", "browser"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StripConfig {
    pub id: String,
    pub label: String,
    pub monitor_volume: f32, // 0.0..1.0 ("You Hear")
    pub monitor_muted: bool,
    pub stream_volume: f32, // 0.0..1.0 ("Stream Hears")
    pub stream_muted: bool,
    pub vod_enabled: bool, // Included in OBS Track 2 (VOD)?
    pub auto_duck: bool,   // Lowered automatically when speaking into Mic?
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvailableAppInfo {
    pub pid: u32,
    pub app_key: String, // canonical lowercase key e.g. "spotify.exe", "chrome.exe"
    pub display_name: String,
    pub process_name: String,
    pub assigned_strip: Option<String>, // None = NOT routed (100% private to user!)
    #[serde(default)]
    pub has_audio_session: bool,
}

fn default_stream_label() -> String {
    "Stream Audio".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouterPersistedConfig {
    #[serde(default)]
    pub manual_v2: bool,
    pub strips: Vec<StripConfig>,
    pub app_assignments: HashMap<String, String>, // ONLY user-selected apps!
    pub monitor_master_volume: f32,
    pub stream_master_volume: f32,
    pub monitor_master_muted: bool,
    pub stream_privacy_shield: bool,
    pub auto_duck_enabled: bool,
    pub obs_ws_port: u16,
    #[serde(default)]
    pub stream_output_device: String, // e.g. "Stream Mix (VB-Audio Hi-Fi Cable)"
    #[serde(default = "default_stream_label")]
    pub custom_cable_label: String,
}

impl Default for RouterPersistedConfig {
    fn default() -> Self {
        Self {
            manual_v2: true,
            strips: default_strips(),
            app_assignments: HashMap::new(), // Starts EMPTY — user chooses apps manually!
            monitor_master_volume: 1.0,
            stream_master_volume: 1.0,
            monitor_master_muted: false,
            stream_privacy_shield: false,
            auto_duck_enabled: true,
            obs_ws_port: 4455,
            stream_output_device: String::new(),
            custom_cable_label: "Stream Audio".into(),
        }
    }
}

fn default_strips() -> Vec<StripConfig> {
    vec![
        StripConfig {
            id: "game".into(),
            label: "Game".into(),
            monitor_volume: 0.85,
            monitor_muted: false,
            stream_volume: 0.75,
            stream_muted: false,
            vod_enabled: true,
            auto_duck: false,
        },
        StripConfig {
            id: "voice".into(),
            label: "Voice Chat".into(),
            monitor_volume: 0.90,
            monitor_muted: false,
            stream_volume: 0.80,
            stream_muted: false,
            vod_enabled: true,
            auto_duck: false,
        },
        StripConfig {
            id: "music".into(),
            label: "Music".into(),
            monitor_volume: 0.55,
            monitor_muted: false,
            stream_volume: 0.35,
            stream_muted: false,
            vod_enabled: false, // Off by default so Twitch/YT VODs stay copyright-free!
            auto_duck: true,    // Smoothly lowers music when you talk!
        },
        StripConfig {
            id: "browser".into(),
            label: "Apps & Browser".into(),
            monitor_volume: 0.80,
            monitor_muted: false,
            stream_volume: 0.70,
            stream_muted: false,
            vod_enabled: true,
            auto_duck: false,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouterState {
    pub strips: Vec<StripConfig>,
    pub available_apps: Vec<AvailableAppInfo>,
    pub monitor_master_volume: f32,
    pub stream_master_volume: f32,
    pub monitor_master_muted: bool,
    pub stream_privacy_shield: bool,
    pub preview_stream_in_headphones: bool,
    pub auto_duck_enabled: bool,
    pub obs_ws_port: u16,
    pub monitor_device_name: String,
    pub stream_output_device: String,
    pub custom_cable_label: String,
    pub cable_options: Vec<OutputCableOption>,
    pub stream_cable_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouterMeterSnapshot {
    pub strip_db: HashMap<String, f32>,
    pub stream_master_db: f32,
    pub vod_master_db: f32,
    pub ducking_active: bool,
    pub obs_live_clients: usize,
    pub obs_vod_clients: usize,
    pub active_app_taps: usize,
    pub stream_cable_active: bool,
}

fn router_config_path() -> PathBuf {
    crate::settings::resolve_config_path("streamer_kit_router.json")
}

pub struct AudioRouter {
    pub config: Arc<Mutex<RouterPersistedConfig>>,
    pub discovered_apps: Arc<Mutex<Vec<AvailableAppInfo>>>,
    pub preview_mode: Arc<AtomicBool>,
    pub live_tx: broadcast::Sender<Arc<Vec<u8>>>,
    pub vod_tx: broadcast::Sender<Arc<Vec<u8>>>,
    pub music_tx: broadcast::Sender<Arc<Vec<u8>>>,
    preview_ring: Arc<Mutex<VecDeque<(f32, f32)>>>,
    preview_pull_samples: Arc<AtomicUsize>,
    preview_version: Arc<AtomicU32>,
    preview_error_flag: Arc<AtomicBool>,
    cable_ring: Arc<Mutex<VecDeque<(f32, f32)>>>,
    cable_pull_samples: Arc<AtomicUsize>,
    cable_active: Arc<AtomicBool>,
    cable_version: Arc<AtomicU32>,
    cable_error_flag: Arc<AtomicBool>,
    cable_callback_ticks: Arc<AtomicU64>,
    mic_ref: Arc<MicEngine>,
    strip_db_bits: [AtomicU32; 4],
    stream_db_bits: AtomicU32,
    vod_db_bits: AtomicU32,
    duck_active: AtomicBool,
    active_taps_count: AtomicU32,
    cached_monitor_device: Mutex<String>,
    cached_cable_options: Mutex<Vec<OutputCableOption>>,
}

impl AudioRouter {
    pub fn new(mic: Arc<MicEngine>) -> Arc<Self> {
        let mut loaded: RouterPersistedConfig = std::fs::read_to_string(router_config_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        // Migrate cleanly to 4-strip manual-selection v2 schema
        if !loaded.manual_v2 || loaded.strips.len() != 4 {
            loaded = RouterPersistedConfig::default();
        }
        loaded
            .app_assignments
            .retain(|_, strip_id| STRIP_IDS.contains(&strip_id.as_str()));

        // Never open AudioRouter on the exact same virtual cable already assigned to AI Mic!
        let mic_out_init = mic.get_profile().selected_output;
        if !mic_out_init.is_empty()
            && loaded
                .stream_output_device
                .eq_ignore_ascii_case(&mic_out_init)
        {
            loaded.stream_output_device.clear();
        }

        let (live_tx, _) = broadcast::channel::<Arc<Vec<u8>>>(32);
        let (vod_tx, _) = broadcast::channel::<Arc<Vec<u8>>>(32);
        let (music_tx, _) = broadcast::channel::<Arc<Vec<u8>>>(32);

        let neg90 = (-90.0_f32).to_bits();
        let router = Arc::new(Self {
            config: Arc::new(Mutex::new(loaded)),
            discovered_apps: Arc::new(Mutex::new(Vec::new())),
            preview_mode: Arc::new(AtomicBool::new(false)),
            live_tx,
            vod_tx,
            music_tx,
            preview_ring: Arc::new(Mutex::new(VecDeque::with_capacity(9600))),
            preview_pull_samples: Arc::new(AtomicUsize::new(480)),
            preview_version: Arc::new(AtomicU32::new(1)),
            preview_error_flag: Arc::new(AtomicBool::new(false)),
            cable_ring: Arc::new(Mutex::new(VecDeque::with_capacity(9600))),
            cable_pull_samples: Arc::new(AtomicUsize::new(480)),
            cable_active: Arc::new(AtomicBool::new(false)),
            cable_version: Arc::new(AtomicU32::new(1)),
            cable_error_flag: Arc::new(AtomicBool::new(false)),
            cable_callback_ticks: Arc::new(AtomicU64::new(0)),
            mic_ref: Arc::clone(&mic),
            strip_db_bits: [
                AtomicU32::new(neg90),
                AtomicU32::new(neg90),
                AtomicU32::new(neg90),
                AtomicU32::new(neg90),
            ],
            stream_db_bits: AtomicU32::new(neg90),
            vod_db_bits: AtomicU32::new(neg90),
            duck_active: AtomicBool::new(false),
            active_taps_count: AtomicU32::new(0),
            cached_monitor_device: Mutex::new("Default Headphones / Speakers".into()),
            cached_cable_options: Mutex::new(Vec::new()),
        });

        Self::spawn_mixer_engine(Arc::clone(&router), mic);
        Self::spawn_preview_player(Arc::clone(&router));
        Self::spawn_stream_cable_player(Arc::clone(&router));

        router
    }

    pub fn save_config(&self) {
        if let Ok(cfg) = self.config.lock() {
            if let Err(e) = crate::settings::atomic_write_json(&router_config_path(), &*cfg) {
                eprintln!("[StreamerKit] Failed to save router config: {e}");
            }
        }
    }

    pub fn list_cable_options(&self, mon_dev: &str) -> Vec<OutputCableOption> {
        let host = cpal::default_host();
        let mic_out = self.mic_ref.get_profile().selected_output;

        let mut opts = Vec::new();
        if let Ok(devs) = host.output_devices() {
            for d in devs {
                let Ok(name) = d.name() else { continue };
                let low = name.to_lowercase();
                // Hide stale 16ch sub-pin of primary VB-CABLE to avoid confusion with AI Mic cable
                if low.contains("16ch") {
                    continue;
                }
                let is_headset = name == mon_dev;
                let is_mic_cable = (!mic_out.is_empty() && name == mic_out)
                    || (mic_out.is_empty() && low.contains("vb-audio virtual cable"));

                let is_rec = !is_headset
                    && !is_mic_cable
                    && (low.contains("streamer kit")
                        || low.contains("stream audio")
                        || low.contains("stream mix")
                        || low.contains("hi-fi")
                        || low.contains("hifi")
                        || low.contains("cable-a")
                        || low.contains("cable-b"));

                let display_label = if is_mic_cable {
                    format!("{name} — [Used by AI Mic]")
                } else if is_headset {
                    format!("{name} — [Your Headset]")
                } else if is_rec {
                    format!("🟢 {name}")
                } else {
                    name.clone()
                };

                opts.push(OutputCableOption {
                    cpal_name: name,
                    display_label,
                    is_recommended_cable: is_rec,
                    is_mic_cable,
                    is_headset,
                });
            }
        }
        opts.sort_by_key(|o| (!o.is_recommended_cable, o.is_mic_cable, o.is_headset));
        opts
    }

    /// Immediately releases `stream_output_device` if it conflicts with the cable selected by AI Mic,
    /// preventing dual WASAPI writers from colliding on the same virtual cable!
    pub fn release_if_conflicting_with_mic(&self, mic_output_device: &str) {
        let trimmed = mic_output_device.trim();
        if trimmed.is_empty() || trimmed == "None (Metering Only)" {
            return;
        }
        let mut changed = false;
        if let Ok(mut cfg) = self.config.lock() {
            if !cfg.stream_output_device.is_empty()
                && cfg.stream_output_device.eq_ignore_ascii_case(trimmed)
            {
                cfg.stream_output_device.clear();
                changed = true;
            }
        }
        if changed {
            self.cable_version.fetch_add(1, Ordering::SeqCst);
            self.save_config();
            // Wait up to 300ms for spawn_stream_cable_player to drop its WASAPI stream
            // before MicEngine opens the same virtual cable.
            for _ in 0..15 {
                if !self.cable_active.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }

    pub fn set_stream_cable(&self, device_name: String, custom_label: Option<String>) -> RouterState {
        {
            let mut cfg = self.config.lock().unwrap_or_else(|e| e.into_inner());
            cfg.stream_output_device = device_name;
            if let Some(lbl) = custom_label {
                if !lbl.trim().is_empty() {
                    cfg.custom_cable_label = lbl.trim().to_string();
                }
            }
        }
        self.cable_version.fetch_add(1, Ordering::SeqCst);
        self.save_config();
        self.get_state()
    }

    pub fn get_state(&self) -> RouterState {
        let mut cfg = self.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let available_apps = self
            .discovered_apps
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let mon_dev = cpal::default_host()
            .default_output_device()
            .and_then(|d| d.name().ok())
            .unwrap_or_else(|| "Default Headphones / Speakers".into());

        let cable_options = self.list_cable_options(&mon_dev);

        // Auto-select pre-installed "Stream Audio (Streamer Kit)" / Hi-Fi Cable out of the box,
        // AND release immediately if the currently selected cable is now used by AI Mic or Headset!
        let current_invalid = cfg.stream_output_device.is_empty()
            || !cable_options.iter().any(|o| {
                o.cpal_name == cfg.stream_output_device && !o.is_mic_cable && !o.is_headset
            });

        if current_invalid {
            let next_dev = cable_options
                .iter()
                .find(|o| o.is_recommended_cable && !o.is_mic_cable && !o.is_headset)
                .map(|o| o.cpal_name.clone())
                .unwrap_or_default();

            if next_dev != cfg.stream_output_device {
                cfg.stream_output_device = next_dev.clone();
                if let Ok(mut g) = self.config.lock() {
                    g.stream_output_device = next_dev;
                }
                self.cable_version.fetch_add(1, Ordering::SeqCst);
                self.save_config();
            }
        }

        if let Ok(mut md) = self.cached_monitor_device.lock() {
            *md = mon_dev.clone();
        }
        if let Ok(mut co) = self.cached_cable_options.lock() {
            *co = cable_options.clone();
        }

        RouterState {
            strips: cfg.strips,
            available_apps,
            monitor_master_volume: cfg.monitor_master_volume,
            stream_master_volume: cfg.stream_master_volume,
            monitor_master_muted: cfg.monitor_master_muted,
            stream_privacy_shield: cfg.stream_privacy_shield,
            preview_stream_in_headphones: self.preview_mode.load(Ordering::Relaxed),
            auto_duck_enabled: cfg.auto_duck_enabled,
            obs_ws_port: cfg.obs_ws_port,
            monitor_device_name: mon_dev,
            stream_output_device: cfg.stream_output_device,
            custom_cable_label: cfg.custom_cable_label,
            cable_options,
            stream_cable_active: self.cable_active.load(Ordering::Relaxed),
        }
    }

    /// Zero-blocking instant state snapshot strictly from in-memory caches.
    /// Guarantees the Audio Router UI renders immediately in <1ms without waiting on Windows COM/WASAPI scans.
    pub fn get_state_instant(&self) -> RouterState {
        let cfg = self.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let available_apps = self
            .discovered_apps
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let mon_dev = self
            .cached_monitor_device
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| "Default Headphones / Speakers".into());
        let cable_options = self
            .cached_cable_options
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default();

        RouterState {
            strips: cfg.strips,
            available_apps,
            monitor_master_volume: cfg.monitor_master_volume,
            stream_master_volume: cfg.stream_master_volume,
            monitor_master_muted: cfg.monitor_master_muted,
            stream_privacy_shield: cfg.stream_privacy_shield,
            preview_stream_in_headphones: self.preview_mode.load(Ordering::Relaxed),
            auto_duck_enabled: cfg.auto_duck_enabled,
            obs_ws_port: cfg.obs_ws_port,
            monitor_device_name: mon_dev,
            stream_output_device: cfg.stream_output_device,
            custom_cable_label: cfg.custom_cable_label,
            cable_options,
            stream_cable_active: self.cable_active.load(Ordering::Relaxed),
        }
    }

    pub fn import_persisted_config(&self, mut next: RouterPersistedConfig) -> RouterState {
        if !next.manual_v2 || next.strips.len() != 4 {
            next.strips = default_strips();
            next.manual_v2 = true;
        }
        for s in &mut next.strips {
            s.monitor_volume = sanitize_volume(s.monitor_volume, 0.0, 1.0, 1.0);
            s.stream_volume = sanitize_volume(s.stream_volume, 0.0, 1.25, 1.0);
        }
        next.monitor_master_volume = sanitize_volume(next.monitor_master_volume, 0.0, 1.0, 1.0);
        next.stream_master_volume = sanitize_volume(next.stream_master_volume, 0.0, 1.25, 1.0);
        next.app_assignments
            .retain(|_, strip_id| STRIP_IDS.contains(&strip_id.as_str()));

        let removed_keys: Vec<String> = {
            let mut g = self.config.lock().unwrap_or_else(|e| e.into_inner());
            let removed = g
                .app_assignments
                .keys()
                .filter(|k| !next.app_assignments.contains_key(*k))
                .cloned()
                .collect();
            *g = next;
            removed
        };

        if !removed_keys.is_empty() {
            let mut restore_keys = HashMap::new();
            for key in removed_keys {
                restore_keys.insert(key, (1.0_f32, false));
            }
            apply_windows_session_volumes(&HashMap::new(), &restore_keys);
        }

        self.cable_version.fetch_add(1, Ordering::SeqCst);
        self.save_config();
        self.sync_windows_sessions_now();
        self.get_state_instant()
    }

    /// Lightweight state snapshot reusing cached audio device enumeration so continuous fader drags
    /// never block on `cpal::output_devices()` or `EnumWindows`.
    fn get_state_fast(&self) -> RouterState {
        let has_cache = self
            .cached_cable_options
            .lock()
            .map(|c| !c.is_empty())
            .unwrap_or(false);
        if !has_cache {
            return self.get_state();
        }
        self.get_state_instant()
    }

    /// Applies updated Windows session volumes immediately using the cached `discovered_apps` PID list,
    /// avoiding a full `EnumWindows` + `OpenProcess` sweep on every slider movement.
    fn apply_cached_session_volumes_fast(&self) {
        let cfg = self.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let apps = self
            .discovered_apps
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let preview = self.preview_mode.load(Ordering::Relaxed);
        let mut vol_targets: HashMap<u32, (f32, bool)> = HashMap::new();
        let mut app_key_targets: HashMap<String, (f32, bool)> = HashMap::new();

        for (app_key, strip_id) in &cfg.app_assignments {
            if let Some(strip) = cfg.strips.iter().find(|s| &s.id == strip_id) {
                let target = compute_applied_monitor_volume(strip, &cfg, preview);
                app_key_targets.insert(app_key.clone(), target);
            }
        }

        for app in &apps {
            if !app.has_audio_session {
                continue;
            }
            if let Some(ref strip_id) = app.assigned_strip {
                if let Some(strip) = cfg.strips.iter().find(|s| &s.id == strip_id) {
                    let target = compute_applied_monitor_volume(strip, &cfg, preview);
                    vol_targets.insert(app.pid, target);
                }
            }
        }
        if !vol_targets.is_empty() || !app_key_targets.is_empty() {
            apply_windows_session_volumes(&vol_targets, &app_key_targets);
        }
    }

    pub fn refresh_sessions(&self) -> RouterState {
        self.sync_windows_sessions_now();
        self.get_state()
    }

    pub fn update_strip(&self, mut updated: StripConfig, persist: bool) -> RouterState {
        updated.monitor_volume = sanitize_volume(updated.monitor_volume, 0.0, 1.0, 1.0);
        updated.stream_volume = sanitize_volume(updated.stream_volume, 0.0, 1.25, 1.0);
        {
            let mut cfg = self.config.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = cfg.strips.iter_mut().find(|s| s.id == updated.id) {
                *st = updated;
            }
        }
        if persist {
            self.save_config();
        }
        self.apply_cached_session_volumes_fast();
        self.get_state_fast()
    }

    /// Assigns `app_key` to `Some(strip_id)` or removes it (`None` -> restores 100% Windows volume and stops capture!)
    pub fn set_app_assignment(&self, app_key: String, strip_id: Option<String>) -> RouterState {
        let clean_key = app_key.trim().to_lowercase();
        let valid_strip = strip_id.filter(|s| STRIP_IDS.contains(&s.as_str()));

        let removed = {
            let mut cfg = self.config.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ref sid) = valid_strip {
                cfg.app_assignments.insert(clean_key.clone(), sid.clone());
                false
            } else {
                cfg.app_assignments.remove(&clean_key).is_some()
            }
        };

        // If user removed an app from the mixer, restore all its PIDs & sessions back to normal 100% unmuted Windows volume!
        if removed {
            let discovered = discover_windows_apps();
            let mut restore_targets = HashMap::new();
            let mut restore_keys = HashMap::new();
            restore_keys.insert(clean_key.clone(), (1.0_f32, false));
            for (pid, key, _, _, has_audio) in discovered {
                if has_audio && key == clean_key {
                    restore_targets.insert(pid, (1.0_f32, false));
                }
            }
            apply_windows_session_volumes(&restore_targets, &restore_keys);
        }

        self.save_config();
        self.sync_windows_sessions_now();
        self.get_state()
    }

    pub fn update_master(
        &self,
        monitor_master_volume: f32,
        stream_master_volume: f32,
        monitor_master_muted: bool,
        stream_privacy_shield: bool,
        preview_stream_in_headphones: bool,
        auto_duck_enabled: bool,
        persist: bool,
    ) -> RouterState {
        {
            let mut cfg = self.config.lock().unwrap_or_else(|e| e.into_inner());
            cfg.monitor_master_volume =
                sanitize_volume(monitor_master_volume, 0.0, 1.0, cfg.monitor_master_volume);
            cfg.stream_master_volume =
                sanitize_volume(stream_master_volume, 0.0, 1.25, cfg.stream_master_volume);
            cfg.monitor_master_muted = monitor_master_muted;
            cfg.stream_privacy_shield = stream_privacy_shield;
            cfg.auto_duck_enabled = auto_duck_enabled;
        }
        let was_preview = self
            .preview_mode
            .swap(preview_stream_in_headphones, Ordering::SeqCst);
        if !was_preview && preview_stream_in_headphones {
            // Pre-fill 30ms silence cushion so headphone preview turns on without an initial underrun click
            if let Ok(mut pq) = self.preview_ring.lock() {
                pq.clear();
                pq.resize(1440, (0.0, 0.0));
            }
        } else if was_preview && !preview_stream_in_headphones {
            if let Ok(mut pq) = self.preview_ring.lock() {
                pq.clear();
            }
        }
        if persist {
            self.save_config();
        }
        self.apply_cached_session_volumes_fast();
        self.get_state_fast()
    }

    pub fn get_meters(&self) -> RouterMeterSnapshot {
        let mut strip_db = HashMap::new();
        for (idx, &id) in STRIP_IDS.iter().enumerate() {
            strip_db.insert(
                id.to_string(),
                f32::from_bits(self.strip_db_bits[idx].load(Ordering::Relaxed)),
            );
        }
        RouterMeterSnapshot {
            strip_db,
            stream_master_db: f32::from_bits(self.stream_db_bits.load(Ordering::Relaxed)),
            vod_master_db: f32::from_bits(self.vod_db_bits.load(Ordering::Relaxed)),
            ducking_active: self.duck_active.load(Ordering::Relaxed),
            obs_live_clients: self.live_tx.receiver_count(),
            obs_vod_clients: self.vod_tx.receiver_count() + self.music_tx.receiver_count(),
            active_app_taps: self.active_taps_count.load(Ordering::Relaxed) as usize,
            stream_cable_active: self.cable_active.load(Ordering::Relaxed),
        }
    }

    /// Forces both the Stream Audio virtual cable and Headphone Preview WASAPI streams
    /// to drop and reopen cleanly (used after Windows sleep/wake, device changes, or manual resync).
    pub fn force_reconnect_outputs(&self) {
        self.cable_error_flag.store(false, Ordering::SeqCst);
        self.preview_error_flag.store(false, Ordering::SeqCst);
        self.cable_callback_ticks.store(0, Ordering::Relaxed);
        self.cable_version.fetch_add(1, Ordering::SeqCst);
        self.preview_version.fetch_add(1, Ordering::SeqCst);
        self.sync_windows_sessions_now();
    }

    pub fn cable_heartbeat_ticks(&self) -> (u64, bool) {
        (
            self.cable_callback_ticks.load(Ordering::Relaxed),
            self.cable_active.load(Ordering::Relaxed),
        )
    }

    pub fn restore_all_sessions_on_exit(&self) {
        self.preview_mode.store(false, Ordering::SeqCst);
        let cfg = self.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let discovered = discover_windows_apps();
        let mut restore_targets = HashMap::new();
        let mut restore_keys = HashMap::new();
        for (app_key, strip_id) in &cfg.app_assignments {
            if let Some(st) = cfg.strips.iter().find(|s| &s.id == strip_id) {
                let eff = (st.monitor_volume * cfg.monitor_master_volume).clamp(0.0, 1.0);
                let muted = st.monitor_muted || cfg.monitor_master_muted || eff <= 0.005;
                let normal_vol = if muted { 0.0 } else { (eff * eff).clamp(0.0, 1.0) };
                restore_keys.insert(app_key.clone(), (normal_vol, muted));
            }
        }
        for (pid, key, _, _, has_audio) in discovered {
            if !has_audio {
                continue;
            }
            // ONLY touch apps the user explicitly added!
            if let Some(&target) = restore_keys.get(&key) {
                restore_targets.insert(pid, target);
            }
        }
        if !restore_targets.is_empty() || !restore_keys.is_empty() {
            apply_windows_session_volumes(&restore_targets, &restore_keys);
        }
    }

    fn sync_windows_sessions_now(&self) {
        let discovered = discover_windows_apps();
        let cfg = self.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let preview = self.preview_mode.load(Ordering::Relaxed);

        let mut list = Vec::new();
        let mut vol_targets: HashMap<u32, (f32, bool)> = HashMap::new();
        let mut app_key_targets: HashMap<String, (f32, bool)> = HashMap::new();

        for (app_key, strip_id) in &cfg.app_assignments {
            if let Some(strip) = cfg.strips.iter().find(|s| &s.id == strip_id) {
                app_key_targets.insert(
                    app_key.clone(),
                    compute_applied_monitor_volume(strip, &cfg, preview),
                );
            }
        }

        for (pid, key, proc_name, display_name, has_audio_session) in discovered {
            let assigned_strip = cfg.app_assignments.get(&key).cloned();

            // STRICT OPT-IN RULE: NEVER touch or capture apps the user did NOT add!
            if has_audio_session {
                if let Some(ref strip_id) = assigned_strip {
                    if let Some(strip) = cfg.strips.iter().find(|s| &s.id == strip_id) {
                        vol_targets.insert(
                            pid,
                            compute_applied_monitor_volume(strip, &cfg, preview),
                        );
                    }
                }
            }

            list.push(AvailableAppInfo {
                pid,
                app_key: key,
                display_name,
                process_name: proc_name,
                assigned_strip,
                has_audio_session,
            });
        }

        if !vol_targets.is_empty() || !app_key_targets.is_empty() {
            apply_windows_session_volumes(&vol_targets, &app_key_targets);
        }

        if let Ok(mut g) = self.discovered_apps.lock() {
            *g = list;
        }
    }

    fn spawn_preview_player(router: Arc<Self>) {
        std::thread::spawn(move || {
            let mut last_ver = u32::MAX;
            let mut active_stream: Option<cpal::Stream> = None;

            loop {
                if router.preview_error_flag.swap(false, Ordering::SeqCst) {
                    drop(active_stream.take());
                    std::thread::sleep(std::time::Duration::from_millis(600));
                    router.preview_version.fetch_add(1, Ordering::SeqCst);
                }

                let cur_ver = router.preview_version.load(Ordering::Relaxed);
                if cur_ver != last_ver {
                    last_ver = cur_ver;
                    drop(active_stream.take());

                    let host = cpal::default_host();
                    if let Some(out_dev) = host.default_output_device() {
                        if let Ok(sup_cfg) = out_dev.default_output_config() {
                            let out_sr = sup_cfg.sample_rate().0;
                            let out_ch = sup_cfg.channels() as usize;
                            let out_fmt = sup_cfg.sample_format();

                            let prev_q = router.preview_ring.clone();
                            let prev_pull = router.preview_pull_samples.clone();
                            let prev_mode = router.preview_mode.clone();
                            let err_flag = router.preview_error_flag.clone();

                            // Pre-fill 30ms silence cushion so preview activation starts click-free
                            if let Ok(mut pq) = prev_q.lock() {
                                pq.clear();
                                pq.resize(1440, (0.0, 0.0));
                            }

                            let ratio = 48000.0_f64 / (out_sr.max(8000) as f64);
                            let mut frac_pos = 0.0_f64;
                            let mut cur_frame = (0.0_f32, 0.0_f32);
                            let mut next_frame = (0.0_f32, 0.0_f32);
                            let mut underrun_guard = StereoUnderrunGuard::new();

                            let mut next_pair_from = move |pq: &mut VecDeque<(f32, f32)>| -> (f32, f32) {
                                if (ratio - 1.0).abs() < 1e-6 {
                                    return underrun_guard.next_pair(pq);
                                }
                                while frac_pos >= 1.0 {
                                    cur_frame = next_frame;
                                    next_frame = underrun_guard.next_pair(pq);
                                    frac_pos -= 1.0;
                                }
                                let f = frac_pos as f32;
                                let l = cur_frame.0 + (next_frame.0 - cur_frame.0) * f;
                                let r = cur_frame.1 + (next_frame.1 - cur_frame.1) * f;
                                frac_pos += ratio;
                                (l, r)
                            };

                            let sc: cpal::StreamConfig = sup_cfg.clone().into();
                            let ch = out_ch.max(1);

                            let stream_res = match out_fmt {
                                SampleFormat::F32 => out_dev.build_output_stream(
                                    &sc,
                                    move |data: &mut [f32], _| {
                                        let n_frames = data.len() / ch;
                                        if n_frames > 0 {
                                            let eq_48k = ((n_frames as f64) * ratio).round() as usize;
                                            prev_pull.store(eq_48k.max(1), Ordering::Relaxed);
                                        }
                                        if !prev_mode.load(Ordering::Relaxed) {
                                            if let Ok(mut pq) = prev_q.try_lock() {
                                                if !pq.is_empty() {
                                                    pq.clear();
                                                }
                                            }
                                            data.fill(0.0);
                                            return;
                                        }
                                        if let Ok(mut pq) = prev_q.lock() {
                                            for frame in data.chunks_mut(ch) {
                                                let (l, r) = next_pair_from(&mut pq);
                                                frame[0] = l;
                                                if frame.len() >= 2 {
                                                    frame[1] = r;
                                                }
                                                for extra in frame.iter_mut().skip(2) {
                                                    *extra = 0.0;
                                                }
                                            }
                                        } else {
                                            data.fill(0.0);
                                        }
                                    },
                                    move |e| {
                                        eprintln!("Preview output error: {e}");
                                        err_flag.store(true, Ordering::SeqCst);
                                    },
                                    None,
                                ),
                                SampleFormat::I16 => out_dev.build_output_stream(
                                    &sc,
                                    move |data: &mut [i16], _| {
                                        let n_frames = data.len() / ch;
                                        if n_frames > 0 {
                                            let eq_48k = ((n_frames as f64) * ratio).round() as usize;
                                            prev_pull.store(eq_48k.max(1), Ordering::Relaxed);
                                        }
                                        if !prev_mode.load(Ordering::Relaxed) {
                                            if let Ok(mut pq) = prev_q.try_lock() {
                                                if !pq.is_empty() {
                                                    pq.clear();
                                                }
                                            }
                                            data.fill(0);
                                            return;
                                        }
                                        if let Ok(mut pq) = prev_q.lock() {
                                            for frame in data.chunks_mut(ch) {
                                                let (l, r) = next_pair_from(&mut pq);
                                                frame[0] =
                                                    (l * 32767.0).clamp(-32768.0, 32767.0) as i16;
                                                if frame.len() >= 2 {
                                                    frame[1] =
                                                        (r * 32767.0).clamp(-32768.0, 32767.0)
                                                            as i16;
                                                }
                                                for extra in frame.iter_mut().skip(2) {
                                                    *extra = 0;
                                                }
                                            }
                                        } else {
                                            data.fill(0);
                                        }
                                    },
                                    move |e| {
                                        eprintln!("Preview output error: {e}");
                                        err_flag.store(true, Ordering::SeqCst);
                                    },
                                    None,
                                ),
                                SampleFormat::I32 => out_dev.build_output_stream(
                                    &sc,
                                    move |data: &mut [i32], _| {
                                        let n_frames = data.len() / ch;
                                        if n_frames > 0 {
                                            let eq_48k = ((n_frames as f64) * ratio).round() as usize;
                                            prev_pull.store(eq_48k.max(1), Ordering::Relaxed);
                                        }
                                        if !prev_mode.load(Ordering::Relaxed) {
                                            if let Ok(mut pq) = prev_q.try_lock() {
                                                if !pq.is_empty() {
                                                    pq.clear();
                                                }
                                            }
                                            data.fill(0);
                                            return;
                                        }
                                        if let Ok(mut pq) = prev_q.lock() {
                                            for frame in data.chunks_mut(ch) {
                                                let (l, r) = next_pair_from(&mut pq);
                                                frame[0] = (l as f64 * 2_147_483_647.0)
                                                    .clamp(-2_147_483_648.0, 2_147_483_647.0)
                                                    as i32;
                                                if frame.len() >= 2 {
                                                    frame[1] = (r as f64 * 2_147_483_647.0)
                                                        .clamp(-2_147_483_648.0, 2_147_483_647.0)
                                                        as i32;
                                                }
                                                for extra in frame.iter_mut().skip(2) {
                                                    *extra = 0;
                                                }
                                            }
                                        } else {
                                            data.fill(0);
                                        }
                                    },
                                    move |e| {
                                        eprintln!("Preview output error: {e}");
                                        err_flag.store(true, Ordering::SeqCst);
                                    },
                                    None,
                                ),
                                SampleFormat::U16 => out_dev.build_output_stream(
                                    &sc,
                                    move |data: &mut [u16], _| {
                                        let n_frames = data.len() / ch;
                                        if n_frames > 0 {
                                            let eq_48k = ((n_frames as f64) * ratio).round() as usize;
                                            prev_pull.store(eq_48k.max(1), Ordering::Relaxed);
                                        }
                                        if !prev_mode.load(Ordering::Relaxed) {
                                            if let Ok(mut pq) = prev_q.try_lock() {
                                                if !pq.is_empty() {
                                                    pq.clear();
                                                }
                                            }
                                            data.fill(32768);
                                            return;
                                        }
                                        if let Ok(mut pq) = prev_q.lock() {
                                            for frame in data.chunks_mut(ch) {
                                                let (l, r) = next_pair_from(&mut pq);
                                                frame[0] = ((l * 32767.0) + 32768.0)
                                                    .clamp(0.0, 65535.0)
                                                    as u16;
                                                if frame.len() >= 2 {
                                                    frame[1] = ((r * 32767.0) + 32768.0)
                                                        .clamp(0.0, 65535.0)
                                                        as u16;
                                                }
                                                for extra in frame.iter_mut().skip(2) {
                                                    *extra = 32768;
                                                }
                                            }
                                        } else {
                                            data.fill(32768);
                                        }
                                    },
                                    move |e| {
                                        eprintln!("Preview output error: {e}");
                                        err_flag.store(true, Ordering::SeqCst);
                                    },
                                    None,
                                ),
                                _ => Err(cpal::BuildStreamError::StreamConfigNotSupported),
                            };

                            if let Ok(stream) = stream_res {
                                if stream.play().is_ok() {
                                    active_stream = Some(stream);
                                }
                            }
                        }
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
        });
    }

    fn spawn_stream_cable_player(router: Arc<Self>) {
        std::thread::spawn(move || {
            let mut last_ver = u32::MAX;
            let mut active_stream: Option<cpal::Stream> = None;

            loop {
                if router.cable_error_flag.swap(false, Ordering::SeqCst) {
                    drop(active_stream.take());
                    router.cable_active.store(false, Ordering::Relaxed);
                    std::thread::sleep(std::time::Duration::from_millis(750));
                    router.cable_version.fetch_add(1, Ordering::SeqCst);
                }

                let cur_ver = router.cable_version.load(Ordering::Relaxed);
                if cur_ver != last_ver {
                    last_ver = cur_ver;
                    drop(active_stream.take());
                    router.cable_active.store(false, Ordering::Relaxed);
                    router.cable_callback_ticks.store(0, Ordering::Relaxed);

                    let target_name = router
                        .config
                        .lock()
                        .map(|c| c.stream_output_device.clone())
                        .unwrap_or_default();

                    if !target_name.is_empty() {
                        // Lock Render & Capture endpoints of virtual cable to identical 48 kHz stereo before opening
                        if let Ok(true) = cable::ensure_virtual_cable_matched_48k(&target_name) {
                            std::thread::sleep(std::time::Duration::from_millis(150));
                        }

                        // Pre-fill 30ms silence cushion so initial WASAPI callbacks never underrun even on 20ms cables
                        if let Ok(mut cq) = router.cable_ring.lock() {
                            cq.clear();
                            cq.resize(1440, (0.0, 0.0));
                        }

                        let host = cpal::default_host();
                        let dev_opt = host
                            .output_devices()
                            .ok()
                            .and_then(|mut ds| ds.find(|d| d.name().ok().as_deref() == Some(target_name.as_str())));

                        if let Some(out_dev) = dev_opt {
                            if let Ok(sup_cfg) = out_dev.default_output_config() {
                                let out_sr = sup_cfg.sample_rate().0;
                                let out_ch = sup_cfg.channels() as usize;
                                let out_fmt = sup_cfg.sample_format();
                                let ring_q = router.cable_ring.clone();
                                let pull_cb = router.cable_pull_samples.clone();
                                let err_flag = router.cable_error_flag.clone();
                                let ticks_cb = router.cable_callback_ticks.clone();

                                let ratio = 48000.0_f64 / (out_sr.max(8000) as f64);
                                let mut frac_pos = 0.0_f64;
                                let mut cur_f = (0.0_f32, 0.0_f32);
                                let mut next_f = (0.0_f32, 0.0_f32);
                                let mut underrun_guard = StereoUnderrunGuard::new();

                                let mut next_pair_from = move |cq: &mut VecDeque<(f32, f32)>| -> (f32, f32) {
                                    if (ratio - 1.0).abs() < 1e-6 {
                                        return underrun_guard.next_pair(cq);
                                    }
                                    while frac_pos >= 1.0 {
                                        cur_f = next_f;
                                        next_f = underrun_guard.next_pair(cq);
                                        frac_pos -= 1.0;
                                    }
                                    let f = frac_pos as f32;
                                    let l = cur_f.0 + (next_f.0 - cur_f.0) * f;
                                    let r = cur_f.1 + (next_f.1 - cur_f.1) * f;
                                    frac_pos += ratio;
                                    (l, r)
                                };

                                let sc_default: cpal::StreamConfig = sup_cfg.clone().into();
                                let ch = out_ch.max(1);

                                let built = match out_fmt {
                                    SampleFormat::F32 => out_dev.build_output_stream(
                                        &sc_default,
                                        move |data: &mut [f32], _| {
                                            ticks_cb.fetch_add(1, Ordering::Relaxed);
                                            let n_frames = data.len() / ch;
                                            if n_frames > 0 {
                                                let eq_48k = ((n_frames as f64) * ratio).round() as usize;
                                                pull_cb.store(eq_48k.max(1), Ordering::Relaxed);
                                            }
                                            if let Ok(mut cq) = ring_q.lock() {
                                                for frame in data.chunks_mut(ch) {
                                                    let (l, r) = next_pair_from(&mut cq);
                                                    frame[0] = l;
                                                    if frame.len() >= 2 {
                                                        frame[1] = r;
                                                    }
                                                    for ex in frame.iter_mut().skip(2) {
                                                        *ex = 0.0;
                                                    }
                                                }
                                            } else {
                                                data.fill(0.0);
                                            }
                                        },
                                        move |e| {
                                            eprintln!("Stream cable output error: {e}");
                                            err_flag.store(true, Ordering::SeqCst);
                                        },
                                        None,
                                    ),
                                    SampleFormat::I16 => out_dev.build_output_stream(
                                        &sc_default,
                                        move |data: &mut [i16], _| {
                                            ticks_cb.fetch_add(1, Ordering::Relaxed);
                                            let n_frames = data.len() / ch;
                                            if n_frames > 0 {
                                                let eq_48k = ((n_frames as f64) * ratio).round() as usize;
                                                pull_cb.store(eq_48k.max(1), Ordering::Relaxed);
                                            }
                                            if let Ok(mut cq) = ring_q.lock() {
                                                for frame in data.chunks_mut(ch) {
                                                    let (l, r) = next_pair_from(&mut cq);
                                                    frame[0] =
                                                        (l * 32767.0).clamp(-32768.0, 32767.0)
                                                            as i16;
                                                    if frame.len() >= 2 {
                                                        frame[1] = (r * 32767.0)
                                                            .clamp(-32768.0, 32767.0)
                                                            as i16;
                                                    }
                                                    for ex in frame.iter_mut().skip(2) {
                                                        *ex = 0;
                                                    }
                                                }
                                            } else {
                                                data.fill(0);
                                            }
                                        },
                                        move |e| {
                                            eprintln!("Stream cable output error: {e}");
                                            err_flag.store(true, Ordering::SeqCst);
                                        },
                                        None,
                                    ),
                                    SampleFormat::I32 => out_dev.build_output_stream(
                                        &sc_default,
                                        move |data: &mut [i32], _| {
                                            ticks_cb.fetch_add(1, Ordering::Relaxed);
                                            let n_frames = data.len() / ch;
                                            if n_frames > 0 {
                                                let eq_48k = ((n_frames as f64) * ratio).round() as usize;
                                                pull_cb.store(eq_48k.max(1), Ordering::Relaxed);
                                            }
                                            if let Ok(mut cq) = ring_q.lock() {
                                                for frame in data.chunks_mut(ch) {
                                                    let (l, r) = next_pair_from(&mut cq);
                                                    frame[0] = (l as f64 * 2_147_483_647.0)
                                                        .clamp(-2_147_483_648.0, 2_147_483_647.0)
                                                        as i32;
                                                    if frame.len() >= 2 {
                                                        frame[1] = (r as f64 * 2_147_483_647.0)
                                                            .clamp(
                                                                -2_147_483_648.0,
                                                                2_147_483_647.0,
                                                            )
                                                            as i32;
                                                    }
                                                    for ex in frame.iter_mut().skip(2) {
                                                        *ex = 0;
                                                    }
                                                }
                                            } else {
                                                data.fill(0);
                                            }
                                        },
                                        move |e| {
                                            eprintln!("Stream cable output error: {e}");
                                            err_flag.store(true, Ordering::SeqCst);
                                        },
                                        None,
                                    ),
                                    SampleFormat::U16 => out_dev.build_output_stream(
                                        &sc_default,
                                        move |data: &mut [u16], _| {
                                            ticks_cb.fetch_add(1, Ordering::Relaxed);
                                            let n_frames = data.len() / ch;
                                            if n_frames > 0 {
                                                let eq_48k = ((n_frames as f64) * ratio).round() as usize;
                                                pull_cb.store(eq_48k.max(1), Ordering::Relaxed);
                                            }
                                            if let Ok(mut cq) = ring_q.lock() {
                                                for frame in data.chunks_mut(ch) {
                                                    let (l, r) = next_pair_from(&mut cq);
                                                    frame[0] = ((l * 32767.0) + 32768.0)
                                                        .clamp(0.0, 65535.0)
                                                        as u16;
                                                    if frame.len() >= 2 {
                                                        frame[1] = ((r * 32767.0) + 32768.0)
                                                            .clamp(0.0, 65535.0)
                                                            as u16;
                                                    }
                                                    for ex in frame.iter_mut().skip(2) {
                                                        *ex = 32768;
                                                    }
                                                }
                                            } else {
                                                data.fill(32768);
                                            }
                                        },
                                        move |e| {
                                            eprintln!("Stream cable output error: {e}");
                                            err_flag.store(true, Ordering::SeqCst);
                                        },
                                        None,
                                    ),
                                    _ => Err(cpal::BuildStreamError::StreamConfigNotSupported),
                                };

                                if let Ok(s) = built {
                                    if s.play().is_ok() {
                                        active_stream = Some(s);
                                        router.cable_active.store(true, Ordering::Relaxed);
                                    }
                                }
                            }
                        }
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
    }

    fn spawn_mixer_engine(router: Arc<Self>, mic: Arc<MicEngine>) {
        // Dedicated 500ms Windows COM/EnumWindows session discovery & cable cache warming thread
        // so neither the 10ms audio loop nor the UI thread ever stalls on WASAPI/COM enumeration!
        let router_sync = router.clone();
        std::thread::spawn(move || {
            let mut ticks: u64 = 0;
            loop {
                router_sync.sync_windows_sessions_now();
                if ticks % 10 == 0 {
                    let _ = router_sync.get_state();
                }
                ticks = ticks.wrapping_add(1);
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        });

        std::thread::spawn(move || {
            // Request 1 ms Windows multimedia timer resolution (paired with timeEndPeriod RAII) + HIGHEST audio thread priority
            #[cfg(windows)]
            struct WinTimerPeriodGuard(u32);
            #[cfg(windows)]
            impl Drop for WinTimerPeriodGuard {
                fn drop(&mut self) {
                    #[link(name = "winmm")]
                    extern "system" {
                        fn timeEndPeriod(uPeriod: u32) -> u32;
                    }
                    unsafe {
                        let _ = timeEndPeriod(self.0);
                    }
                }
            }
            #[cfg(windows)]
            let _timer_period_guard = {
                use windows::Win32::System::Threading::{
                    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
                };
                #[link(name = "winmm")]
                extern "system" {
                    fn timeBeginPeriod(uPeriod: u32) -> u32;
                }
                unsafe {
                    let _ = timeBeginPeriod(1);
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                }
                WinTimerPeriodGuard(1)
            };
            const HOP: usize = 480; // 10.0 ms @ 48 kHz
            let mut taps: HashMap<u32, ProcessAudioTap> = HashMap::new();
            let mut smooth_inv_comp: HashMap<u32, f32> = HashMap::new();
            let mut duck_gain = 1.0_f32;
            let mut next_deadline = std::time::Instant::now();

            loop {
                let cfg = router
                    .config
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|e| e.into_inner().clone());
                let all_apps = router
                    .discovered_apps
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|e| e.into_inner().clone());
                let is_preview = router.preview_mode.load(Ordering::Relaxed);

                // Select non-overlapping PIDs ONLY for apps manually assigned by the user:
                // - Prefer active audio-session PIDs (`has_audio_session == true`) so multi-process apps
                //   like Chrome/Steam/Overwolf never double-capture via INCLUDE_TARGET_PROCESS_TREE.
                // - If an assigned app is open on desktop but currently silent (`has_audio_session == false`),
                //   pre-tap only its single root (lowest) PID so first audio is caught immediately.
                let mut grouped_assigned: HashMap<&str, Vec<&AvailableAppInfo>> = HashMap::new();
                for app in &all_apps {
                    if app.assigned_strip.is_some() {
                        grouped_assigned
                            .entry(app.app_key.as_str())
                            .or_default()
                            .push(app);
                    }
                }

                let mut routed_pids: HashSet<u32> = HashSet::new();
                for entries in grouped_assigned.values() {
                    let has_any_audio = entries.iter().any(|e| e.has_audio_session);
                    if has_any_audio {
                        for e in entries.iter().filter(|e| e.has_audio_session) {
                            routed_pids.insert(e.pid);
                        }
                    } else if let Some(root) = entries.iter().min_by_key(|e| e.pid) {
                        routed_pids.insert(root.pid);
                    }
                }

                // Immediately stop & drop any tap that was removed or closed!
                taps.retain(|pid, tap| {
                    let keep = routed_pids.contains(pid) && tap.alive.load(Ordering::Relaxed);
                    if !keep {
                        tap.stop();
                    }
                    keep
                });
                smooth_inv_comp.retain(|pid, _| routed_pids.contains(pid));
                for &pid in &routed_pids {
                    taps.entry(pid).or_insert_with(|| ProcessAudioTap::spawn(pid));
                }
                router
                    .active_taps_count
                    .store(taps.len() as u32, Ordering::Relaxed);

                // Voice Auto-Ducking (-8.5 dB when speaking into Phase 1 AI Mic)
                let speaking = cfg.auto_duck_enabled && mic.is_voice_active();
                router.duck_active.store(speaking, Ordering::Relaxed);
                let target_duck = if speaking { 0.38_f32 } else { 1.0_f32 }; // ~ -8.4 dB
                let duck_coeff = if target_duck < duck_gain { 0.28 } else { 0.035 };
                duck_gain += duck_coeff * (target_duck - duck_gain);

                let mut strip_bufs: [[(f32, f32); HOP]; 4] = [[(0.0, 0.0); HOP]; 4];

                for app in &all_apps {
                    let Some(ref sid) = app.assigned_strip else {
                        continue;
                    };
                    let Some(strip_idx) = STRIP_IDS.iter().position(|&id| id == sid) else {
                        continue;
                    };
                    let strip = &cfg.strips[strip_idx];

                    let (applied_win_vol, applied_mute) =
                        compute_applied_monitor_volume(strip, &cfg, is_preview);

                    let target_inv_comp = if !app.has_audio_session {
                        1.0
                    } else if !applied_mute && applied_win_vol >= MONITOR_WHISPER_FLOOR * 0.5 {
                        (1.0 / applied_win_vol).min(MAX_INV_COMP_GAIN)
                    } else {
                        0.0
                    };

                    if let Some(tap) = taps.get(&app.pid) {
                        let mut hop_raw = [(0.0_f32, 0.0_f32); HOP];
                        let mut hop_count = 0usize;
                        let mut hop_peak = 0.0_f32;
                        if let Ok(mut q) = tap.stereo_ring.lock() {
                            for f in 0..HOP {
                                if let Some((l, r)) = q.pop_front() {
                                    hop_raw[f] = (l, r);
                                    hop_peak = hop_peak.max(l.abs().max(r.abs()));
                                    hop_count = f + 1;
                                } else {
                                    break;
                                }
                            }
                        }
                        if hop_count > 0 {
                            let prev_ic = *smooth_inv_comp.get(&app.pid).unwrap_or(&1.0);
                            let inv_comp =
                                compute_safe_inv_comp(prev_ic, target_inv_comp, hop_peak);
                            smooth_inv_comp.insert(app.pid, inv_comp);
                            for f in 0..hop_count {
                                let (l, r) = hop_raw[f];
                                strip_bufs[strip_idx][f].0 += (l * inv_comp).clamp(-1.5, 1.5);
                                strip_bufs[strip_idx][f].1 += (r * inv_comp).clamp(-1.5, 1.5);
                            }
                        }
                    }
                }

                let mut live_mix = [(0.0_f32, 0.0_f32); HOP];
                let mut vod_mix = [(0.0_f32, 0.0_f32); HOP];
                let mut music_only_mix = [(0.0_f32, 0.0_f32); HOP];

                for s_idx in 0..4 {
                    let strip = &cfg.strips[s_idx];
                    let mut raw_peak = 0.0_f32;
                    let str_gain = if cfg.stream_privacy_shield || strip.stream_muted {
                        0.0
                    } else {
                        let d = if strip.auto_duck { duck_gain } else { 1.0 };
                        strip.stream_volume * cfg.stream_master_volume * d
                    };

                    for f in 0..HOP {
                        let (raw_l, raw_r) = strip_bufs[s_idx][f];
                        raw_peak = raw_peak.max(raw_l.abs().max(raw_r.abs()));
                        let out_l = raw_l * str_gain;
                        let out_r = raw_r * str_gain;
                        live_mix[f].0 += out_l;
                        live_mix[f].1 += out_r;
                        if strip.vod_enabled {
                            vod_mix[f].0 += out_l;
                            vod_mix[f].1 += out_r;
                        } else {
                            music_only_mix[f].0 += out_l;
                            music_only_mix[f].1 += out_r;
                        }
                    }

                    let db = 20.0 * (raw_peak + 1e-5).log10();
                    router.strip_db_bits[s_idx].store(db.to_bits(), Ordering::Relaxed);
                }

                let mut live_bytes = Vec::with_capacity(HOP * 4);
                let mut vod_bytes = Vec::with_capacity(HOP * 4);
                let mut music_bytes = Vec::with_capacity(HOP * 4);
                let mut live_peak = 0.0_f32;
                let mut vod_peak = 0.0_f32;

                let need_music = router.music_tx.receiver_count() > 0;

                for f in 0..HOP {
                    let ll = soft_limit(live_mix[f].0);
                    let lr = soft_limit(live_mix[f].1);
                    live_peak = live_peak.max(ll.abs().max(lr.abs()));
                    let li_l = (ll * 32767.0) as i16;
                    let li_r = (lr * 32767.0) as i16;
                    live_bytes.extend_from_slice(&li_l.to_le_bytes());
                    live_bytes.extend_from_slice(&li_r.to_le_bytes());

                    let vl = soft_limit(vod_mix[f].0);
                    let vr = soft_limit(vod_mix[f].1);
                    vod_peak = vod_peak.max(vl.abs().max(vr.abs()));
                    let vi_l = (vl * 32767.0) as i16;
                    let vi_r = (vr * 32767.0) as i16;
                    vod_bytes.extend_from_slice(&vi_l.to_le_bytes());
                    vod_bytes.extend_from_slice(&vi_r.to_le_bytes());

                    if need_music {
                        let ml = soft_limit(music_only_mix[f].0);
                        let mr = soft_limit(music_only_mix[f].1);
                        let mi_l = (ml * 32767.0) as i16;
                        let mi_r = (mr * 32767.0) as i16;
                        music_bytes.extend_from_slice(&mi_l.to_le_bytes());
                        music_bytes.extend_from_slice(&mi_r.to_le_bytes());
                    }
                }

                router
                    .stream_db_bits
                    .store((20.0 * (live_peak + 1e-5).log10()).to_bits(), Ordering::Relaxed);
                router
                    .vod_db_bits
                    .store((20.0 * (vod_peak + 1e-5).log10()).to_bits(), Ordering::Relaxed);

                let mut limited_live = [(0.0_f32, 0.0_f32); HOP];
                let mut limited_peak = 0.0_f32;
                if is_preview || router.cable_active.load(Ordering::Relaxed) {
                    for f in 0..HOP {
                        let ll = soft_limit(live_mix[f].0);
                        let lr = soft_limit(live_mix[f].1);
                        limited_peak = limited_peak.max(ll.abs().max(lr.abs()));
                        limited_live[f] = (ll, lr);
                    }
                }

                if is_preview {
                    let prev_pull = router.preview_pull_samples.load(Ordering::Relaxed);
                    if let Ok(mut pq) = router.preview_ring.lock() {
                        push_stereo_with_drift_compensation(
                            &mut pq,
                            &limited_live,
                            limited_peak,
                            prev_pull,
                        );
                    }
                }

                if router.cable_active.load(Ordering::Relaxed) {
                    let cable_pull = router.cable_pull_samples.load(Ordering::Relaxed);
                    if let Ok(mut cq) = router.cable_ring.lock() {
                        push_stereo_with_drift_compensation(
                            &mut cq,
                            &limited_live,
                            limited_peak,
                            cable_pull,
                        );
                    }
                }

                if router.live_tx.receiver_count() > 0 {
                    let _ = router.live_tx.send(Arc::new(live_bytes));
                }
                if router.vod_tx.receiver_count() > 0 {
                    let _ = router.vod_tx.send(Arc::new(vod_bytes));
                }
                if need_music {
                    let _ = router.music_tx.send(Arc::new(music_bytes));
                }

                next_deadline += std::time::Duration::from_millis(10);
                let now = std::time::Instant::now();
                if next_deadline > now {
                    std::thread::sleep(next_deadline - now);
                } else {
                    next_deadline = now;
                }
            }
        });
    }
}

/// Minimum non-zero linear Windows session volume (`-80 dBFS`, 80x quieter than legacy 0.008)
/// used when an app is muted for the user ("You" = 0% or muted) while still active on Stream.
/// Keeps Windows 11 Process Loopback (32-bit IEEE float) alive with zero audible bleed in headphones.
const MONITOR_WHISPER_FLOOR: f32 = 0.0001;
const MAX_INV_COMP_GAIN: f32 = 10_500.0;

fn compute_applied_monitor_volume(
    strip: &StripConfig,
    cfg: &RouterPersistedConfig,
    preview: bool,
) -> (f32, bool) {
    let want_stream = !cfg.stream_privacy_shield
        && !strip.stream_muted
        && strip.stream_volume > 0.005
        && cfg.stream_master_volume > 0.005;

    let effective_mon = (strip.monitor_volume * cfg.monitor_master_volume).clamp(0.0, 1.0);
    let mon_muted = strip.monitor_muted
        || cfg.monitor_master_muted
        || effective_mon <= 0.005;

    if preview || mon_muted {
        if want_stream {
            (MONITOR_WHISPER_FLOOR, false)
        } else {
            (0.0, true)
        }
    } else {
        // Perceptual audio taper (x^2.0) so low fader percentages feel natural while remaining
        // strictly invertible for lossless Stream recovery via `1.0 / applied_win_vol`.
        let tapered = (effective_mon * effective_mon).clamp(MONITOR_WHISPER_FLOOR, 1.0);
        (tapered, false)
    }
}

#[inline]
fn sanitize_volume(val: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        fallback.clamp(min, max)
    }
}

/// Safely transitions inverse monitor-volume compensation without clipping queued pre-change frames.
/// Always enforces a strict peak ceiling (`hop_peak * gain <= 1.25`) whenever gain > 1.0 so neither
/// rapid volume drops nor empty-hop timing jitter can ever cause a pre-change distortion blast.
fn compute_safe_inv_comp(prev_ic: f32, target_inv_comp: f32, hop_peak: f32) -> f32 {
    let mut next_ic = if target_inv_comp <= prev_ic {
        target_inv_comp
    } else if hop_peak > 1e-6 && hop_peak * target_inv_comp > 1.25 {
        prev_ic.min(1.25 / hop_peak)
    } else {
        target_inv_comp
    };
    if hop_peak > 1e-6 && next_ic > 1.0 && hop_peak * next_ic > 1.25 {
        next_ic = (1.25 / hop_peak).min(next_ic);
    }
    next_ic
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    if x.abs() <= 0.85 {
        x
    } else {
        x.signum() * (0.85 + 0.14 * ((x.abs() - 0.85) * 4.0).tanh())
    }
}

/// Click-free stereo underrun guard for WASAPI output callbacks:
/// smoothly decays on buffer dry-out and crossfades back in over 32 samples (~0.66 ms).
struct StereoUnderrunGuard {
    last_pair: (f32, f32),
    in_underrun: bool,
    fade_step: u32,
    fade_start: (f32, f32),
}

impl StereoUnderrunGuard {
    fn new() -> Self {
        Self {
            last_pair: (0.0, 0.0),
            in_underrun: false,
            fade_step: 32,
            fade_start: (0.0, 0.0),
        }
    }

    #[inline]
    fn next_pair(&mut self, q: &mut VecDeque<(f32, f32)>) -> (f32, f32) {
        match q.pop_front() {
            Some(v) => {
                if self.in_underrun {
                    self.in_underrun = false;
                    self.fade_start = self.last_pair;
                    self.fade_step = 0;
                }
                let out = if self.fade_step < 32 {
                    self.fade_step += 1;
                    let t = (self.fade_step as f32) / 32.0;
                    (
                        self.fade_start.0 + (v.0 - self.fade_start.0) * t,
                        self.fade_start.1 + (v.1 - self.fade_start.1) * t,
                    )
                } else {
                    v
                };
                self.last_pair = out;
                out
            }
            None => {
                self.in_underrun = true;
                self.last_pair.0 *= 0.965;
                self.last_pair.1 *= 0.965;
                self.last_pair
            }
        }
    }
}

const ROUTER_SILENCE_PEAK: f32 = 0.0018;
const ROUTER_TROUGH_MARGIN_48K: usize = 672; // 14 ms safety margin @ 48 kHz

/// Burst-aware bidirectional stereo clock-drift compensation for 48 kHz router outputs
/// (Stream Virtual Cable & Headphone Preview). Eliminates raw 1-sample pops and fast-clock underruns.
fn push_stereo_with_drift_compensation(
    q: &mut VecDeque<(f32, f32)>,
    frames: &[(f32, f32)],
    frame_peak: f32,
    observed_pull_48k: usize,
) -> bool {
    if frames.is_empty() {
        return false;
    }
    let burst = observed_pull_48k.max(frames.len()).clamp(480, 1440);
    let target_post = (burst + ROUTER_TROUGH_MARGIN_48K).clamp(1152, 2112); // 24..44 ms post-push peak
    let low_water_post = target_post.saturating_sub(192); // -4 ms
    let critical_low_post = target_post.saturating_sub(336); // -7 ms
    let silence_snap_post = target_post + 144; // +3 ms
    let soft_drift_post = target_post + 240; // +5 ms
    let fast_drift_post = target_post + 576; // +12 ms
    let hard_cap_post = target_post + 1056; // +22 ms

    let projected_post = q.len() + frames.len();

    // 1. Symmetric Silence-Snap & Silence-Refill
    if frame_peak < ROUTER_SILENCE_PEAK {
        if projected_post > silence_snap_post {
            q.extend(frames.iter().copied());
            let drop_n = q.len().saturating_sub(target_post);
            let drop_tail = drop_n.min(frames.len());
            for _ in 0..drop_tail {
                q.pop_back();
            }
            let drop_head = drop_n.saturating_sub(drop_tail);
            for _ in 0..drop_head {
                q.pop_front();
            }
            return false;
        }
        if projected_post < low_water_post {
            q.extend(frames.iter().copied());
            let pad_n = target_post.saturating_sub(q.len());
            for _ in 0..pad_n {
                q.push_back((0.0, 0.0));
            }
            return false;
        }
    }

    // 2. Proportional bidirectional linear resampling during active audio (click-free)
    let resample_delta: isize = if frames.len() >= 120 {
        if projected_post > fast_drift_post {
            -12
        } else if projected_post > soft_drift_post {
            -5
        } else if projected_post < critical_low_post {
            9
        } else if projected_post < low_water_post {
            5
        } else {
            0
        }
    } else {
        0
    };

    if resample_delta != 0 {
        let target_n = (frames.len() as isize + resample_delta).max(1) as usize;
        let last_idx = frames.len() - 1;
        for k in 0..target_n {
            let pos = (k as f64) * (last_idx as f64) / ((target_n - 1).max(1) as f64);
            let i0 = pos.floor() as usize;
            let i1 = (i0 + 1).min(last_idx);
            let frac = (pos - i0 as f64) as f32;
            let l = frames[i0].0 + (frames[i1].0 - frames[i0].0) * frac;
            let r = frames[i0].1 + (frames[i1].1 - frames[i0].1) * frac;
            q.push_back((l, r));
        }
    } else {
        q.extend(frames.iter().copied());
    }

    // 3. Click-free 32-sample crossfaded hard ceiling
    if q.len() > hard_cap_post {
        let anchor = q.front().copied().unwrap_or((0.0, 0.0));
        let drop_n = q.len().saturating_sub(target_post);
        for _ in 0..drop_n {
            q.pop_front();
        }
        let fade_len = 32.min(q.len());
        for i in 0..fade_len {
            let t = (i + 1) as f32 / (fade_len as f32 + 1.0);
            let cur = q[i];
            q[i] = (
                anchor.0 * (1.0 - t) + cur.0 * t,
                anchor.1 * (1.0 - t) + cur.1 * t,
            );
        }
        return true;
    }
    false
}

/// Discovers all running user apps on Windows 11:
/// 1. Every audio session across ALL active `eRender` playback devices (`has_audio_session = true`),
///    using `PROCESS_QUERY_LIMITED_INFORMATION` + `QueryFullProcessImageNameW` so Chromium sandboxed
///    `AudioService` processes, MSIX/UWP apps (`Spotify`, `WhatsApp`), elevated apps, and anti-cheat
///    games are 100% detected (never blocked by `PROCESS_VM_READ`).
/// 2. Every open visible desktop app window (`EnumWindows` + `ApplicationFrameHost` UWP child unwrap)
///    so apps that haven't played audio yet can still be pre-selected in `+ App` immediately.
#[cfg(windows)]
struct ComMtaGuard {
    should_uninit: bool,
}

#[cfg(windows)]
impl ComMtaGuard {
    unsafe fn init() -> Self {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

#[cfg(windows)]
impl Drop for ComMtaGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
}

#[cfg(windows)]
fn resolve_exe_name(pid: u32) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let name = full.rsplit(['\\', '/']).next()?.trim();
        if name.is_empty() {
            None
        } else {
            Some(name.to_string())
        }
    }
}

#[cfg(windows)]
fn discover_windows_apps() -> Vec<(u32, String, String, String, bool)> {
    use windows::core::Interface;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::Media::Audio::{
        eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2,
        IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId,
        IsWindowVisible,
    };

    unsafe extern "system" fn enum_top_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != 0 {
                let vec = &mut *(lparam.0 as *mut Vec<(HWND, u32)>);
                vec.push((hwnd, pid));
            }
        }
        BOOL(1)
    }

    unsafe extern "system" fn enum_uwp_children(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 {
            let vec = &mut *(lparam.0 as *mut Vec<u32>);
            vec.push(pid);
        }
        BOOL(1)
    }

    let mut result: Vec<(u32, String, String, String, bool)> = Vec::new();
    let mut seen_pids: HashSet<u32> = HashSet::new();
    let self_pid = std::process::id();

    unsafe {
        let _com_guard = ComMtaGuard::init();

        // Pass 1: Enumerate audio sessions across ALL active playback endpoints
        if let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        {
            if let Ok(endpoints) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                let dev_count = endpoints.GetCount().unwrap_or(0);
                for d_idx in 0..dev_count {
                    let Ok(device) = endpoints.Item(d_idx) else {
                        continue;
                    };
                    let Ok(manager): Result<IAudioSessionManager2, _> =
                        device.Activate(CLSCTX_ALL, None)
                    else {
                        continue;
                    };
                    let Ok(session_enum) = manager.GetSessionEnumerator() else {
                        continue;
                    };
                    let count = session_enum.GetCount().unwrap_or(0);

                    for i in 0..count {
                        let Ok(ctrl) = session_enum.GetSession(i) else {
                            continue;
                        };
                        let Ok(ctrl2): Result<IAudioSessionControl2, _> = ctrl.cast() else {
                            continue;
                        };
                        if ctrl2.GetState().ok() == Some(AudioSessionStateExpired) {
                            continue;
                        }
                        let pid = ctrl2.GetProcessId().unwrap_or(0);
                        if pid == 0 || pid == self_pid || !seen_pids.insert(pid) {
                            continue;
                        }
                        let Some(proc_name) = resolve_exe_name(pid) else {
                            continue;
                        };
                        let Some((app_key, display_name)) = canonical_app_info(&proc_name) else {
                            continue;
                        };
                        result.push((pid, app_key, proc_name, display_name, true));
                    }
                }
            }
        }

        // Pass 2: Enumerate open desktop application windows (catches silent/paused apps too!)
        let mut top_windows: Vec<(HWND, u32)> = Vec::with_capacity(64);
        let _ = EnumWindows(
            Some(enum_top_windows),
            LPARAM(&mut top_windows as *mut Vec<(HWND, u32)> as isize),
        );

        for (hwnd, owner_pid) in top_windows {
            if owner_pid == 0 || owner_pid == self_pid {
                continue;
            }
            let Some(owner_exe) = resolve_exe_name(owner_pid) else {
                continue;
            };

            // Unwrap UWP / MSIX apps hosted inside ApplicationFrameHost.exe (e.g., WhatsApp, Apple Music)
            if owner_exe.eq_ignore_ascii_case("ApplicationFrameHost.exe") {
                let mut child_pids: Vec<u32> = Vec::new();
                let _ = EnumChildWindows(
                    hwnd,
                    Some(enum_uwp_children),
                    LPARAM(&mut child_pids as *mut Vec<u32> as isize),
                );
                for cpid in child_pids {
                    if cpid == 0 || cpid == owner_pid || cpid == self_pid || !seen_pids.insert(cpid)
                    {
                        continue;
                    }
                    let Some(cexe) = resolve_exe_name(cpid) else {
                        continue;
                    };
                    if let Some((app_key, display_name)) = canonical_app_info(&cexe) {
                        result.push((cpid, app_key, cexe, display_name, false));
                    }
                }
                continue;
            }

            if !seen_pids.insert(owner_pid) {
                continue;
            }
            if let Some((app_key, display_name)) = canonical_app_info(&owner_exe) {
                result.push((owner_pid, app_key, owner_exe, display_name, false));
            }
        }
    }

    result.sort_by(|a, b| {
        b.4.cmp(&a.4)
            .then_with(|| a.3.to_lowercase().cmp(&b.3.to_lowercase()))
    });
    result
}

/// Maps raw process executable names to `(canonical_app_key, friendly_display_name)`,
/// filtering out OS daemons, shell helpers, and Meld/OBS/StreamerKit (to prevent CUE feedback loops).
fn canonical_app_info(proc_name: &str) -> Option<(String, String)> {
    let low = proc_name.trim().to_lowercase();
    if low.is_empty() {
        return None;
    }

    // Exclude Windows OS services, shell hosts, overlays without user audio, OBS, Meld & StreamerKit
    const IGNORED_EXES: &[&str] = &[
        "audiodg.exe",
        "svchost.exe",
        "conhost.exe",
        "csrss.exe",
        "dwm.exe",
        "explorer.exe",
        "sihost.exe",
        "taskhostw.exe",
        "ctfmon.exe",
        "fontdrvhost.exe",
        "runtimebroker.exe",
        "searchhost.exe",
        "searchindexer.exe",
        "startmenuexperiencehost.exe",
        "shellexperiencehost.exe",
        "textinputhost.exe",
        "lockapp.exe",
        "widgetservice.exe",
        "widgets.exe",
        "phoneexperiencehost.exe",
        "crossdeviceresume.exe",
        "securityhealthsystray.exe",
        "securityhealthservice.exe",
        "smartscreen.exe",
        "systemsettings.exe",
        "applicationframehost.exe",
        "backgroundtaskhost.exe",
        "dllhost.exe",
        "rundll32.exe",
        "nvcontainer.exe",
        "nvdisplay.container.exe",
        "nvidia overlay.exe",
        "nvidia share.exe",
        "rtkauduservice64.exe",
        "crashpad_handler.exe",
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "windowsterminal.exe",
        "openconsole.exe",
        "msedgewebview2.exe",
        "obs64.exe",
        "obs32.exe",
        "meldstudio.exe",
        "meld.exe",
        "streamerkit.exe",
        "streamer-kit.exe",
    ];
    if IGNORED_EXES.contains(&low.as_str())
        || low.contains("meld studio")
        || low.contains("streamer-kit")
        || low.contains("streamerkit")
    {
        return None;
    }

    let mapped: (&str, &str) = match low.as_str() {
        "chrome.exe" => ("chrome.exe", "Google Chrome"),
        "msedge.exe" => ("msedge.exe", "Microsoft Edge"),
        "brave.exe" => ("brave.exe", "Brave Browser"),
        "firefox.exe" => ("firefox.exe", "Mozilla Firefox"),
        "opera.exe" => ("opera.exe", "Opera Browser"),
        "vivaldi.exe" => ("vivaldi.exe", "Vivaldi"),
        "arc.exe" => ("arc.exe", "Arc Browser"),
        "discord.exe" => ("discord.exe", "Discord"),
        "discordptb.exe" => ("discordptb.exe", "Discord PTB"),
        "discordcanary.exe" => ("discordcanary.exe", "Discord Canary"),
        "whatsapp.exe" | "whatsapp.root.exe" => ("whatsapp.exe", "WhatsApp"),
        "telegram.exe" => ("telegram.exe", "Telegram"),
        "teams.exe" | "ms-teams.exe" => ("teams.exe", "Microsoft Teams"),
        "zoom.exe" => ("zoom.exe", "Zoom"),
        "spotify.exe" => ("spotify.exe", "Spotify"),
        "applemusic.exe" => ("applemusic.exe", "Apple Music"),
        "itunes.exe" => ("itunes.exe", "iTunes"),
        "vlc.exe" => ("vlc.exe", "VLC Media Player"),
        "foobar2000.exe" => ("foobar2000.exe", "foobar2000"),
        "steam.exe" | "steamwebhelper.exe" => ("steam.exe", "Steam"),
        "overwolf.exe"
        | "overwolfbrowser.exe"
        | "overwolfhelper.exe"
        | "overwolfhelper64.exe" => ("overwolf.exe", "Overwolf"),
        "awakened poe trade.exe" => ("awakened poe trade.exe", "Awakened PoE Trade"),
        "pathofexile.exe"
        | "pathofexilesteam.exe"
        | "pathofexile_x64.exe"
        | "pathofexile_x64steam.exe" => (low.as_str(), "Path of Exile"),
        "pathofexile2.exe" | "pathofexile2steam.exe" => (low.as_str(), "Path of Exile 2"),
        "valorant-win64-shipping.exe" | "valorant.exe" => {
            ("valorant-win64-shipping.exe", "VALORANT")
        }
        "cs2.exe" => ("cs2.exe", "Counter-Strike 2"),
        "dota2.exe" => ("dota2.exe", "Dota 2"),
        "r5apex.exe" | "r5apex_dx12.exe" => (low.as_str(), "Apex Legends"),
        "overwatch.exe" => ("overwatch.exe", "Overwatch 2"),
        "league of legends.exe" => ("league of legends.exe", "League of Legends"),
        "fortniteclient-win64-shipping.exe" => ("fortniteclient-win64-shipping.exe", "Fortnite"),
        "javaw.exe" => ("javaw.exe", "Minecraft / Java"),
        "wallpaper64.exe" | "wallpaper32.exe" => (low.as_str(), "Wallpaper Engine"),
        _ => {
            let base = proc_name
                .strip_suffix(".exe")
                .or_else(|| proc_name.strip_suffix(".EXE"))
                .unwrap_or(proc_name);
            let mut chars = base.chars();
            let pretty = match chars.next() {
                None => base.to_string(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            };
            return Some((low, pretty));
        }
    };

    Some((mapped.0.to_string(), mapped.1.to_string()))
}

#[cfg(not(windows))]
fn discover_windows_apps() -> Vec<(u32, String, String, String, bool)> {
    vec![]
}

/// Applies per-process Windows session volumes across ALL active `eRender` playback devices in a single pass.
/// Matches both cached PIDs and canonical `app_key` names so multi-process apps (Spotify, Chrome, Discord)
/// and newly spawned audio sessions are silenced/adjusted immediately with zero delay.
#[cfg(windows)]
fn apply_windows_session_volumes(
    targets: &HashMap<u32, (f32, bool)>,
    app_key_targets: &HashMap<String, (f32, bool)>,
) {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2,
        IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

    if targets.is_empty() && app_key_targets.is_empty() {
        return;
    }
    let self_pid = std::process::id();

    unsafe {
        let _com_guard = ComMtaGuard::init();
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return;
        };
        let Ok(endpoints) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return;
        };
        let dev_count = endpoints.GetCount().unwrap_or(0);
        for d_idx in 0..dev_count {
            let Ok(device) = endpoints.Item(d_idx) else {
                continue;
            };
            let Ok(manager): Result<IAudioSessionManager2, _> = device.Activate(CLSCTX_ALL, None)
            else {
                continue;
            };
            let Ok(session_enum) = manager.GetSessionEnumerator() else {
                continue;
            };
            let count = session_enum.GetCount().unwrap_or(0);
            for i in 0..count {
                let Ok(ctrl) = session_enum.GetSession(i) else {
                    continue;
                };
                let Ok(ctrl2): Result<IAudioSessionControl2, _> = ctrl.cast() else {
                    continue;
                };
                if ctrl2.GetState().ok() == Some(AudioSessionStateExpired) {
                    continue;
                }
                let pid = ctrl2.GetProcessId().unwrap_or(0);
                if pid == 0 || pid == self_pid {
                    continue;
                }
                let matched = targets.get(&pid).copied().or_else(|| {
                    if app_key_targets.is_empty() {
                        return None;
                    }
                    let exe = resolve_exe_name(pid)?;
                    let (app_key, _) = canonical_app_info(&exe)?;
                    app_key_targets.get(&app_key).copied()
                });
                if let Some((volume, muted)) = matched {
                    if let Ok(sav) = ctrl.cast::<ISimpleAudioVolume>() {
                        let cur_v = sav.GetMasterVolume().unwrap_or(-1.0);
                        let cur_m = sav.GetMute().map(|b| b.as_bool()).unwrap_or(!muted);
                        let clamped = volume.clamp(0.0, 1.0);
                        if (cur_v - clamped).abs() > 1e-5 {
                            let _ = sav.SetMasterVolume(clamped, std::ptr::null());
                        }
                        if cur_m != muted {
                            let _ = sav.SetMute(muted, std::ptr::null());
                        }
                    }
                }
            }
        }
    }
}

#[cfg(not(windows))]
fn apply_windows_session_volumes(
    _targets: &HashMap<u32, (f32, bool)>,
    _app_key_targets: &HashMap<String, (f32, bool)>,
) {
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_drift_compensation_prevents_fast_clock_underrun_and_slow_clock_clicks() {
        let mut q = VecDeque::with_capacity(4096);
        q.resize(1440, (0.0, 0.0)); // 30ms prefill
        let hop: Vec<(f32, f32)> = (0..480)
            .map(|i| {
                let s = ((i as f32) * 0.05).sin() * 0.4;
                (s, -s)
            })
            .collect();

        // Virtual cable clock running +0.2% faster with 20ms (960-frame) bursts
        let mut guard = StereoUnderrunGuard::new();
        for step in 0..1000 {
            let trimmed = push_stereo_with_drift_compensation(&mut q, &hop, 0.4, 960);
            assert!(!trimmed, "Steady fast-clock stream must never hard-trim");
            if step % 2 == 1 {
                for _ in 0..962 {
                    assert!(!q.is_empty(), "Router ring must never underrun on fast 20ms cable");
                    let _ = guard.next_pair(&mut q);
                }
            }
        }

        // Verify silence-refill restores an empty ring immediately
        let mut starved = VecDeque::new();
        let silent = vec![(0.0_f32, 0.0_f32); 480];
        push_stereo_with_drift_compensation(&mut starved, &silent, 0.0, 960);
        assert!(starved.len() >= 1440, "Silence-refill must restore cushion immediately");

        // Verify StereoUnderrunGuard fades back in smoothly instead of popping
        let mut g = StereoUnderrunGuard::new();
        let mut empty = VecDeque::new();
        let _ = g.next_pair(&mut empty);
        let mut resumed = VecDeque::from(vec![(0.9_f32, -0.9_f32); 64]);
        let first = g.next_pair(&mut resumed);
        assert!(first.0.abs() < 0.05 && first.1.abs() < 0.05);
    }

    #[test]
    fn monitor_zero_uses_inaudible_whisper_floor_and_safe_inv_comp_prevents_clipping() {
        let mut cfg = RouterPersistedConfig::default();
        let mut strip = cfg.strips[2].clone(); // Music
        strip.monitor_volume = 0.0;
        strip.monitor_muted = false;
        strip.stream_volume = 0.77;
        strip.stream_muted = false;

        // YOU = 0%, STREAM = 77%: uses -80 dB inaudible floor (not -42 dB 0.008) so loopback stays alive
        let (vol, muted) = compute_applied_monitor_volume(&strip, &cfg, false);
        assert!(!muted);
        assert!((vol - MONITOR_WHISPER_FLOOR).abs() < 1e-7);

        // YOU = 0%, STREAM = 0%: true Windows OS mute
        strip.stream_volume = 0.0;
        let (vol_both_off, muted_both_off) = compute_applied_monitor_volume(&strip, &cfg, false);
        assert_eq!(vol_both_off, 0.0);
        assert!(muted_both_off);

        // Master YOU = 0%, Strip YOU = 80%, STREAM = 77%: also drops to inaudible whisper floor
        strip.monitor_volume = 0.8;
        strip.stream_volume = 0.77;
        cfg.monitor_master_volume = 0.0;
        let (vol_master_zero, muted_master_zero) =
            compute_applied_monitor_volume(&strip, &cfg, false);
        assert!(!muted_master_zero);
        assert!((vol_master_zero - MONITOR_WHISPER_FLOOR).abs() < 1e-7);

        // Peak-guarded inverse gain transition prevents clipping on pre-change buffered frames
        let target_ic = 1.0 / MONITOR_WHISPER_FLOOR; // 10,000x
        // While old loud frames (peak 0.5) are still draining, keep prev_ic (1.0) -> ZERO clip!
        let ic_before_arrival = compute_safe_inv_comp(1.0, target_ic, 0.5);
        assert!(ic_before_arrival * 0.5 <= 1.25);
        assert!((ic_before_arrival - 1.0).abs() < 1e-6);

        // The instant attenuated frames arrive (peak 0.00005), snap cleanly to 10,000x -> recovers 0.5!
        let ic_after_arrival = compute_safe_inv_comp(ic_before_arrival, target_ic, 0.00005);
        assert!((ic_after_arrival - target_ic).abs() < 1e-3);
        assert!((ic_after_arrival * 0.00005 - 0.5).abs() < 1e-4);

        // Unmuting (target_ic drops back to 1.0) drops instantaneously -> ZERO clip!
        assert_eq!(compute_safe_inv_comp(target_ic, 1.0, 0.00005), 1.0);

        // Even if prev_ic already equals target_ic (e.g. after a silent gap), a sudden loud
        // pre-change packet (peak 0.5) must still be peak-capped <= 1.25 -> ZERO distortion blast!
        let ic_same_target_loud = compute_safe_inv_comp(target_ic, target_ic, 0.5);
        assert!(ic_same_target_loud * 0.5 <= 1.2501);

        // Non-finite volumes (NaN / Inf) must fall back cleanly instead of poisoning the mixer
        assert_eq!(sanitize_volume(f32::NAN, 0.0, 1.0, 0.8), 0.8);
        assert_eq!(sanitize_volume(f32::INFINITY, 0.0, 1.25, 1.0), 1.0);
        assert_eq!(sanitize_volume(-0.5, 0.0, 1.0, 1.0), 0.0);
        assert_eq!(sanitize_volume(2.0, 0.0, 1.25, 1.0), 1.25);
    }
}


