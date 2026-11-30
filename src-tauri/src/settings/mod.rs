use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn default_true() -> bool {
    true
}
fn default_false() -> bool {
    false
}
fn default_80() -> u32 {
    80
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppGlobalSettings {
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default = "default_false")]
    pub always_hide_from_taskbar: bool,
    #[serde(default = "default_false")]
    pub start_minimized_to_tray: bool,
    #[serde(default = "default_false")]
    pub launch_at_startup: bool,
    #[serde(default = "default_true")]
    pub lock_hw_mic_volume: bool,
    #[serde(default = "default_80")]
    pub hw_mic_target_pct: u32,
    #[serde(default = "default_true")]
    pub ultra_low_latency: bool,
    #[serde(default = "default_true")]
    pub auto_recover_audio: bool,
}

impl Default for AppGlobalSettings {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            minimize_to_tray: true,
            always_hide_from_taskbar: false,
            start_minimized_to_tray: false,
            launch_at_startup: false,
            lock_hw_mic_volume: true,
            hw_mic_target_pct: 80,
            ultra_low_latency: true,
            auto_recover_audio: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HwMicStatus {
    pub device_name: String,
    pub volume_pct: u32,
    pub is_windows_default: bool,
    pub locked: bool,
    pub target_pct: u32,
}

/// Resolves config file path: uses executable directory in portable mode (if already present
/// or `portable.flag` exists and folder is writable), otherwise uses `%APPDATA%\StreamerKit\`.
pub fn resolve_config_path(filename: &str) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let local = dir.join(filename);
            if local.exists() || dir.join("portable.flag").exists() {
                return local;
            }
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join("StreamerKit");
        let _ = std::fs::create_dir_all(&dir);
        return dir.join(filename);
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(filename)))
        .unwrap_or_else(|| PathBuf::from(filename))
}

fn app_settings_path() -> PathBuf {
    resolve_config_path("streamer_kit_app_settings.json")
}

pub struct AppSettingsManager {
    pub inner: Arc<Mutex<AppGlobalSettings>>,
}

impl AppSettingsManager {
    pub fn new() -> Self {
        let loaded: AppGlobalSettings = std::fs::read_to_string(app_settings_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        sync_windows_startup_registry(loaded.launch_at_startup);

        Self {
            inner: Arc::new(Mutex::new(loaded)),
        }
    }

    pub fn get(&self) -> AppGlobalSettings {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn update(&self, mut next: AppGlobalSettings) -> AppGlobalSettings {
        next.hw_mic_target_pct = next.hw_mic_target_pct.clamp(10, 100);
        sync_windows_startup_registry(next.launch_at_startup);
        if let Ok(mut g) = self.inner.lock() {
            *g = next.clone();
        }
        if let Ok(json) = serde_json::to_string_pretty(&next) {
            let _ = std::fs::write(app_settings_path(), json);
        }
        next
    }
}

fn is_virtual_capture_name(name: &str) -> bool {
    let low = name.to_lowercase();
    low.contains("cable")
        || low.contains("vb-audio")
        || low.contains("virtual")
        || low.contains("voicemeeter")
        || low.contains("sonar")
        || low.contains("wave link")
        || low.contains("stereo mix")
        || low.contains("streamer kit")
        || low.contains("stream audio")
        || low.contains("stream mix")
        || low.contains("hi-fi")
        || low.contains("hifi")
}

/// Reads or sets the Windows System Hardware Capture Volume (`IAudioEndpointVolume`) for the
/// physical PnP microphone (never touching virtual cables like `CABLE Output`).
#[cfg(windows)]
pub fn get_or_set_physical_mic_volume(
    preferred_input: Option<&str>,
    set_pct: Option<u32>,
) -> Option<(String, u32, bool)> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED, STGM_READ,
    };

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    unsafe {
        let _com = ComGuard(CoInitializeEx(None, COINIT_MULTITHREADED).is_ok());
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;

        // Check which endpoint ID is currently the Windows Default Capture Device
        let default_id: String = enumerator
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .ok()
            .and_then(|dev| {
                let raw = dev.GetId().ok()?;
                let s = raw.to_string().unwrap_or_default();
                CoTaskMemFree(Some(raw.0 as *const _));
                Some(s)
            })
            .unwrap_or_default();

        let collection = enumerator
            .EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
            .ok()?;
        let count = collection.GetCount().unwrap_or(0);

        let mut candidates: Vec<(IMMDevice, String, bool)> = Vec::new();

        for i in 0..count {
            let Ok(dev) = collection.Item(i) else { continue };
            let dev_id = dev
                .GetId()
                .ok()
                .map(|raw| {
                    let s = raw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(raw.0 as *const _));
                    s
                })
                .unwrap_or_default();

            let friendly_name = dev
                .OpenPropertyStore(STGM_READ)
                .ok()
                .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName).ok())
                .and_then(|prop| {
                    let pwstr = PropVariantToStringAlloc(&prop).ok()?;
                    let s = pwstr.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(pwstr.0 as *const _));
                    Some(s)
                })
                .unwrap_or_else(|| format!("Microphone {}", i + 1));

            if is_virtual_capture_name(&friendly_name) {
                continue;
            }

            let is_win_default = !default_id.is_empty() && dev_id == default_id;
            candidates.push((dev, friendly_name, is_win_default));
        }

        if candidates.is_empty() {
            return None;
        }

        let pref_clean = preferred_input
            .map(|s| s.trim())
            .filter(|s| !s.is_empty() && !is_virtual_capture_name(s));

        // Priority 1: Exact match with selected physical mic in StreamerKit (e.g. "Microphone (3- USB PnP Audio Device)")
        let chosen_idx = pref_clean
            .and_then(|pref| {
                candidates
                    .iter()
                    .position(|(_, name, _)| name.eq_ignore_ascii_case(pref))
            })
            // Priority 2: USB PnP mic that is also Windows Default
            .or_else(|| {
                candidates.iter().position(|(_, name, is_def)| {
                    *is_def && name.to_lowercase().contains("pnp")
                })
            })
            // Priority 3: Windows Default physical capture mic
            .or_else(|| candidates.iter().position(|(_, _, is_def)| *is_def))
            // Priority 4: Any USB PnP capture mic
            .or_else(|| {
                candidates
                    .iter()
                    .position(|(_, name, _)| name.to_lowercase().contains("pnp"))
            })
            // Priority 5: First non-virtual physical capture mic
            .unwrap_or(0);

        let (ref dev, ref name, is_def) = candidates[chosen_idx];
        let ep_vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;

        if let Some(pct) = set_pct {
            let target_scalar = (pct.clamp(10, 100) as f32) / 100.0;
            let cur_scalar = ep_vol.GetMasterVolumeLevelScalar().unwrap_or(target_scalar);
            if (cur_scalar - target_scalar).abs() > 0.005 {
                let _ = ep_vol.SetMasterVolumeLevelScalar(target_scalar, std::ptr::null());
            }
            if ep_vol.GetMute().map(|b| b.as_bool()).unwrap_or(false) {
                let _ = ep_vol.SetMute(false, std::ptr::null());
            }
        }

        let final_scalar = ep_vol.GetMasterVolumeLevelScalar().unwrap_or(0.80);
        let final_pct = (final_scalar * 100.0).round().clamp(0.0, 100.0) as u32;

        Some((name.clone(), final_pct, is_def))
    }
}

#[cfg(not(windows))]
pub fn get_or_set_physical_mic_volume(
    _preferred_input: Option<&str>,
    _set_pct: Option<u32>,
) -> Option<(String, u32, bool)> {
    None
}

#[cfg(windows)]
pub fn sync_windows_startup_registry(enable: bool) {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe {
        let subkey = to_wide_null("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let val_name = to_wide_null("StreamerKit");
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
        .is_ok()
        {
            if enable {
                if let Ok(exe_path) = std::env::current_exe() {
                    let cmd = format!("\"{}\"", exe_path.display());
                    let wide_val = to_wide_null(&cmd);
                    let byte_slice = std::slice::from_raw_parts(
                        wide_val.as_ptr() as *const u8,
                        wide_val.len() * 2,
                    );
                    let _ = RegSetValueExW(
                        hkey,
                        PCWSTR(val_name.as_ptr()),
                        0,
                        REG_SZ,
                        Some(byte_slice),
                    );
                }
            } else {
                let _ = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
            }
            let _ = RegCloseKey(hkey);
        }
    }
}

#[cfg(not(windows))]
pub fn sync_windows_startup_registry(_enable: bool) {}
