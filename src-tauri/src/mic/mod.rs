use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use deep_filter_rt::tract::{DfParams, DfTract, RuntimeParams};
use hush_vani::{Hush, HushStream};
use ndarray::Array2;
use nnnoiseless::{DenoiseState, FRAME_SIZE};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::f32::consts::PI;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    Arc, Condvar, Mutex,
};

const DSP_SAMPLE_RATE: f32 = 48000.0;
const LOOKAHEAD_SAMPLES: usize = 96; // 2.0 ms @ 48 kHz (tight ultra-low latency!)
const LIMITER_LOOKAHEAD: usize = 48; // 1.0 ms @ 48 kHz

#[cfg(windows)]
fn boost_realtime_audio_thread() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
    };
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

#[cfg(not(windows))]
fn boost_realtime_audio_thread() {}

static SHARED_HUSH: Lazy<Option<Arc<Hush>>> = Lazy::new(|| Hush::new().ok().map(Arc::new));

fn default_ai_engine() -> String {
    "deepfilter".into()
}
fn default_true() -> bool {
    true
}
fn default_false() -> bool {
    false
}
fn default_deesser_amount() -> f32 {
    0.45
}
fn default_target_lufs() -> f32 {
    -18.0
}
fn default_hpf_hz() -> f32 {
    80.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EqFilterBand {
    pub index: usize,
    pub enabled: bool,
    pub filter_type: String,
    pub frequency: f32,
    pub gain: f32,
    pub q: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoiseGateConfig {
    pub enabled: bool,
    pub threshold_db: f32,
    pub auto_enabled: bool,
    pub auto_offset_db: f32,
    #[serde(default = "default_true")]
    pub speech_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressorConfig {
    pub enabled: bool,
    pub amount: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoiseReductionConfig {
    pub enabled: bool,
    pub background: f32,
    pub impact_enabled: bool,
    pub impact: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiNoiseCancelingConfig {
    pub enabled: bool,
    pub mix: f32,
    #[serde(default = "default_ai_engine")]
    pub engine: String, // "deepfilter" | "rnnoise"
    #[serde(default = "default_true")]
    pub post_filter: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BroadcastPolishConfig {
    #[serde(default = "default_true")]
    pub low_cut_enabled: bool,
    #[serde(default = "default_hpf_hz")]
    pub low_cut_hz: f32,
    #[serde(default = "default_false")]
    pub sm7b_warmth_enabled: bool,
    #[serde(default)]
    pub warmth_amount: f32,
    #[serde(default = "default_true")]
    pub deesser_enabled: bool,
    #[serde(default = "default_deesser_amount")]
    pub deesser_amount: f32,
    #[serde(default = "default_false")]
    pub agc_enabled: bool,
    #[serde(default = "default_target_lufs")]
    pub target_lufs: f32,
}

impl Default for BroadcastPolishConfig {
    fn default() -> Self {
        Self {
            low_cut_enabled: true,
            low_cut_hz: 80.0,
            sm7b_warmth_enabled: false,
            warmth_amount: 0.30,
            deesser_enabled: true,
            deesser_amount: 0.45,
            agc_enabled: false,
            target_lufs: -18.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SonarMicPreset {
    pub id: String,
    pub name: String,
    pub parametric_eq_enabled: bool,
    pub filters: Vec<EqFilterBand>,
    pub noise_gate: NoiseGateConfig,
    pub compressor: CompressorConfig,
    pub noise_reduction: NoiseReductionConfig,
    pub ai_noise_canceling: AiNoiseCancelingConfig,
    pub aec_enabled: bool,
    #[serde(default)]
    pub is_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicDspSettings {
    pub bypass: bool,
    pub input_gain_db: f32,
    pub active_preset_id: String,
    pub parametric_eq_enabled: bool,
    pub filters: Vec<EqFilterBand>,
    pub noise_gate: NoiseGateConfig,
    pub compressor: CompressorConfig,
    pub noise_reduction: NoiseReductionConfig,
    pub ai_noise_canceling: AiNoiseCancelingConfig,
    pub aec_enabled: bool,
    #[serde(default)]
    pub broadcast: BroadcastPolishConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedMicProfile {
    pub selected_input: String,
    pub selected_output: String,
    pub auto_start_mic: bool,
    pub favorites: Vec<String>,
    pub custom_presets: Vec<SonarMicPreset>,
    pub settings: MicDspSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicMeterSnapshot {
    pub running: bool,
    pub muted: bool,
    pub input_db: f32,
    pub output_db: f32,
    pub noise_floor_db: f32,
    pub gate_open: bool,
    pub gain_reduction_db: f32,
    pub deesser_gr_db: f32,
    pub agc_gain_db: f32,
    pub lufs_short: f32,
    pub vad_prob: f32,
    pub lsnr_db: f32,
    pub primary_speaker_prob: f32,
    pub recording_test: bool,
    pub playing_test: bool,
    pub has_test_clip: bool,
    pub test_clip_secs: f32,
    pub route_status: String,
    #[serde(default)]
    pub latency_total_ms: f32,
    #[serde(default)]
    pub latency_input_ms: f32,
    #[serde(default)]
    pub latency_dsp_ms: f32,
    #[serde(default)]
    pub latency_algo_ms: f32,
    #[serde(default)]
    pub latency_output_ms: f32,
    #[serde(default)]
    pub latency_health: String,
    #[serde(default)]
    pub underrun_count: u32,
    #[serde(default)]
    pub backlog_trim_count: u32,
    #[serde(default)]
    pub recovering: bool,
    #[serde(default)]
    pub recovery_count: u32,
    #[serde(default)]
    pub last_recovery_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_default: bool,
}

/// Direct-Form I Biquad: immune to coefficient-change state clicks/crackles!
#[derive(Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    fn set_identity(&mut self) {
        self.b0 = 1.0;
        self.b1 = 0.0;
        self.b2 = 0.0;
        self.a1 = 0.0;
        self.a2 = 0.0;
    }

    fn update(&mut self, filter_type: &str, freq: f32, gain_db: f32, q: f32, sample_rate: f32) {
        let f0 = freq.clamp(20.0, sample_rate * 0.45);
        let q_val = q.clamp(0.15, 12.0);
        let g_db = gain_db.clamp(-15.0, 15.0);
        let w0 = 2.0 * PI * f0 / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q_val);
        let a = 10.0_f32.powf(g_db / 40.0);

        let (b0, b1, b2, a0, a1, a2) = match filter_type {
            "lowShelving" | "lowShelf" => {
                let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0),
                    a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha),
                    (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0),
                    (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha,
                )
            }
            "highShelving" | "highShelf" => {
                let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0),
                    a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha),
                    (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos_w0),
                    (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha,
                )
            }
            "highPass" | "highPassFilter" => (
                (1.0 + cos_w0) * 0.5,
                -(1.0 + cos_w0),
                (1.0 + cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            "lowPass" | "lowPassFilter" => (
                (1.0 - cos_w0) * 0.5,
                1.0 - cos_w0,
                (1.0 - cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            "bandPass" => (
                sin_w0 * 0.5,
                0.0,
                -sin_w0 * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            _ => (
                // peakingEQ
                1.0 + alpha * a,
                -2.0 * cos_w0,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos_w0,
                1.0 - alpha / a,
            ),
        };

        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let mut y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        if !y.is_finite() || y.abs() < 1e-20 {
            if !y.is_finite() {
                self.x1 = 0.0;
                self.x2 = 0.0;
                self.y1 = 0.0;
                self.y2 = 0.0;
            }
            y = 0.0;
        }
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Rock-Solid Glitch-Free Studio Microphone DSP Chain (runs on its own dedicated worker thread!)
/// Combines:
///  - Stage 0: Smooth C1-Continuous >2.8kHz Vowel-Aware De-Clicker (erases mouse/keyboard clicks mid-sentence with ZERO step static!)
///  - Stage 1: Native 48kHz DeepFilterNet3 (single pristine STFT path — zero 16kHz resampling or comb-filtering!)
///             + Time-Aligned Hush AVX2 + RNNoise Sidechain Analyzers
///  - Stage 3: Auto-Calibrating Close-Mic Proximity Expander (tracks your near-field voice level and rejects distant speakers/kitchen noise in other rooms even between words!)
struct MicDspProcessor {
    // Stage 0: Virtual Shock-Mount (<120 Hz Table-Knock Spike Tamer) + Phase-Exact 1st-Order De-Clicker (>1.35 kHz)
    shock_lp_state: f32,
    thump_fast_env: f32,
    thump_slow_env: f32,
    shock_gain_smooth: f32,
    click_voicing_lp: Biquad,
    click_lp_state: f32,
    voicing_env: f32,
    click_fast_env: f32,
    click_slow_env: f32,
    click_gain_smooth: f32,

    // Stage 1: Native 48kHz DeepFilterNet3 + Time-Aligned Hush AVX2 & RNNoise Sidechain
    df_tract: DfTract,
    df_in: Array2<f32>,
    df_out: Array2<f32>,
    rnnoise: Box<DenoiseState<'static>>,
    hush_stream: Option<HushStream>,
    decim_lpf1: Biquad,
    decim_lpf2: Biquad,
    raw_align_buf: Vec<f32>,
    raw_align_idx: usize,
    prev_hush_in_rms: f32,
    vad_hist: [f32; 2],
    prim_10ms: f32,
    lsnr_10ms: f32,
    primary_prob_smooth: f32,

    // Stage 2: Post-Denoiser 24 dB/oct Linkwitz-Riley Low-Cut HPF (85 Hz)
    lr4_hpf1: Biquad,
    lr4_hpf2: Biquad,

    // Stage 3: Close-Mic Proximity Tracker + Fast Inter-Syllable Downward Expander
    lookahead_buf: [f32; LOOKAHEAD_SAMPLES],
    lookahead_idx: usize,
    sc_hpf: Biquad,
    sc_lpf: Biquad,
    noise_floor_rms: f32,
    speech_env: f32,
    near_voice_peak_db: f32,
    hysteresis_open: bool,
    gate_gain: f32,
    speech_hold_frames: u32,

    // Stage 4: Optional Clean SM7B Static Voicing (zero dynamic biquad mutation!)
    sm7b_chest: Biquad,
    sm7b_mud: Biquad,
    sm7b_presence: Biquad,
    sm7b_smooth: Biquad,

    // Stage 5: 10-Band Sonar Parametric EQ (Direct-Form I — zero crackles!)
    eq_bands: Vec<Biquad>,
    last_version: u64,

    // Stage 6: Optional BS.1770 Speech-Gated Gentle Auto-Leveler (clamped max +3.0 dB so room never swells!)
    k_shelf: Biquad,
    k_hpf: Biquad,
    k_power_smooth: f32,
    agc_gain_db: f32,

    // Stage 7: Zero-Zipper Dual-Envelope Broadcast Optical Compressor
    comp_env: f32,
    comp_fast_peak: f32,
    comp_gain_smooth: f32,

    // Stage 8: Phase-Perfect 1st-Order Split-Band dbx-902 Relative De-Esser
    deess_lp_state: f32,
    deess_body_bpf: Biquad,
    deess_sib_env: f32,
    deess_body_env: f32,
    deess_gain: f32,
    deess_gr_db: f32,
    deess_meter_hold_db: f32,

    // Stage 9: 1.0ms Lookahead True-Peak Limiter (-1.0 dBTP)
    lim_buf: [f32; LIMITER_LOOKAHEAD],
    lim_idx: usize,
    limiter_gain: f32,

    // Telemetry
    last_gain_reduction_db: f32,
    last_gate_open: bool,
    last_vad_prob: f32,
    last_lsnr_db: f32,
    last_primary_prob: f32,
    last_lufs: f32,
}

impl MicDspProcessor {
    fn new() -> Self {
        // Keep DeepFilterNet3 Stage 1 + Stage 2 active even in noisy rooms (-25 dB min)
        // with gentle post-filter beta (0.008) — zero musical-noise static around sharp keyboard transients!
        let r_params = RuntimeParams::default()
            .with_thresholds(-25.0, 200.0, 200.0)
            .with_post_filter(0.016);
        let df_tract =
            DfTract::new(DfParams::default(), &r_params).unwrap_or_else(|_| DfTract::default());
        let ch = df_tract.ch;
        let hop = df_tract.hop_size;

        let hush_stream = SHARED_HUSH.as_ref().map(|h| HushStream::new(Arc::clone(h)));

        // Stage 0: 650 Hz voicing detector (click split uses phase-exact 1st-order RC @ 1.35 kHz)
        let mut click_voicing_lp = Biquad::identity();
        click_voicing_lp.update("lowPass", 650.0, 0.0, 0.7071, DSP_SAMPLE_RATE);

        // 4th-order Butterworth @ 6.4 kHz anti-aliasing filter for Hush 16kHz sidechain
        let xover_hz = 6400.0;
        let mut decim_lpf1 = Biquad::identity();
        let mut decim_lpf2 = Biquad::identity();
        decim_lpf1.update("lowPass", xover_hz, 0.0, 0.5412, DSP_SAMPLE_RATE);
        decim_lpf2.update("lowPass", xover_hz, 0.0, 1.3066, DSP_SAMPLE_RATE);

        let mut lr4_hpf1 = Biquad::identity();
        let mut lr4_hpf2 = Biquad::identity();
        lr4_hpf1.update("highPass", 85.0, 0.0, 0.5412, DSP_SAMPLE_RATE);
        lr4_hpf2.update("highPass", 85.0, 0.0, 1.3066, DSP_SAMPLE_RATE);

        // Wide Vocal Bandpass (200 Hz - 3600 Hz): captures all vowels, 'm'/'n' nasals, and consonants cleanly!
        let mut sc_hpf = Biquad::identity();
        sc_hpf.update("highPass", 200.0, 0.0, 0.7071, DSP_SAMPLE_RATE);
        let mut sc_lpf = Biquad::identity();
        sc_lpf.update("lowPass", 3600.0, 0.0, 0.7071, DSP_SAMPLE_RATE);

        let sm7b_chest = Biquad::identity();
        let sm7b_mud = Biquad::identity();
        let sm7b_presence = Biquad::identity();
        let sm7b_smooth = Biquad::identity();

        let mut k_shelf = Biquad::identity();
        k_shelf.update("highShelving", 1681.97, 4.0, 0.7071, DSP_SAMPLE_RATE);
        let mut k_hpf = Biquad::identity();
        k_hpf.update("highPass", 38.13, 0.0, 0.5, DSP_SAMPLE_RATE);

        let mut deess_body_bpf = Biquad::identity();
        deess_body_bpf.update("bandPass", 1000.0, 0.0, 0.7, DSP_SAMPLE_RATE);

        Self {
            shock_lp_state: 0.0,
            thump_fast_env: 0.0,
            thump_slow_env: 0.0005,
            shock_gain_smooth: 1.0,
            click_voicing_lp,
            click_lp_state: 0.0,
            voicing_env: 0.0,
            click_fast_env: 0.0,
            click_slow_env: 0.0005,
            click_gain_smooth: 1.0,
            df_tract,
            df_in: Array2::<f32>::zeros((ch, hop)),
            df_out: Array2::<f32>::zeros((ch, hop)),
            rnnoise: DenoiseState::new(),
            hush_stream,
            decim_lpf1,
            decim_lpf2,
            raw_align_buf: vec![0.0; FRAME_SIZE],
            raw_align_idx: 0,
            prev_hush_in_rms: 0.0,
            vad_hist: [0.0; 2],
            prim_10ms: 0.0,
            lsnr_10ms: -15.0,
            primary_prob_smooth: 0.0,
            lr4_hpf1,
            lr4_hpf2,
            lookahead_buf: [0.0; LOOKAHEAD_SAMPLES],
            lookahead_idx: 0,
            sc_hpf,
            sc_lpf,
            noise_floor_rms: 0.0006,
            speech_env: 0.0,
            near_voice_peak_db: -26.0,
            hysteresis_open: false,
            gate_gain: 0.0,
            speech_hold_frames: 0,
            sm7b_chest,
            sm7b_mud,
            sm7b_presence,
            sm7b_smooth,
            eq_bands: vec![Biquad::identity(); 10],
            last_version: u64::MAX,
            k_shelf,
            k_hpf,
            k_power_smooth: 1e-6,
            agc_gain_db: 0.0,
            comp_env: 0.0,
            comp_fast_peak: 0.0,
            comp_gain_smooth: 1.0,
            deess_lp_state: 0.0,
            deess_body_bpf,
            deess_sib_env: 0.0,
            deess_body_env: 0.0,
            deess_gain: 1.0,
            deess_gr_db: 0.0,
            deess_meter_hold_db: 0.0,
            lim_buf: [0.0; LIMITER_LOOKAHEAD],
            lim_idx: 0,
            limiter_gain: 1.0,
            last_gain_reduction_db: 0.0,
            last_gate_open: false,
            last_vad_prob: 0.0,
            last_lsnr_db: -15.0,
            last_primary_prob: 0.0,
            last_lufs: -60.0,
        }
    }

    fn sync_if_needed(&mut self, cfg: &MicDspSettings, version: u64) {
        if version == self.last_version {
            return;
        }
        self.last_version = version;

        let hpf_hz = cfg.broadcast.low_cut_hz.clamp(50.0, 140.0);
        self.lr4_hpf1.update("highPass", hpf_hz, 0.0, 0.5412, DSP_SAMPLE_RATE);
        self.lr4_hpf2.update("highPass", hpf_hz, 0.0, 1.3066, DSP_SAMPLE_RATE);

        if cfg.ai_noise_canceling.enabled {
            let mix = cfg.ai_noise_canceling.mix.clamp(0.0, 1.0);
            let lim_db = if mix >= 0.99 {
                75.0
            } else if mix <= 0.01 {
                0.0
            } else {
                (-20.0 * (1.0 - mix).log10() * 2.0).clamp(0.0, 75.0)
            };
            self.df_tract.set_atten_lim(lim_db);
            self.df_tract
                .set_pf_beta(if cfg.ai_noise_canceling.post_filter { 0.016 } else { 0.0 });
        }

        // Authentic Shure SM7B Dynamic Capsule Voicing vs Bright USB Condenser:
        // Rich 145Hz proximity chest warmth + 380Hz boxy room cut + 2.8kHz broadcast presence + gentle 7.8kHz air balance
        let w = cfg.broadcast.warmth_amount.clamp(0.0, 1.0);
        self.sm7b_chest
            .update("lowShelving", 145.0, 5.5 * w, 0.7071, DSP_SAMPLE_RATE);
        self.sm7b_mud
            .update("peakingEQ", 380.0, -4.5 * w, 1.15, DSP_SAMPLE_RATE);
        self.sm7b_presence
            .update("peakingEQ", 2800.0, 3.0 * w, 0.85, DSP_SAMPLE_RATE);
        self.sm7b_smooth
            .update("highShelving", 7800.0, -2.5 * w, 0.7071, DSP_SAMPLE_RATE);

        for i in 0..10 {
            if let Some(band) = cfg.filters.get(i) {
                if band.enabled {
                    self.eq_bands[i].update(
                        &band.filter_type,
                        band.frequency,
                        band.gain,
                        band.q,
                        DSP_SAMPLE_RATE,
                    );
                } else {
                    self.eq_bands[i].set_identity();
                }
            } else {
                self.eq_bands[i].set_identity();
            }
        }
    }

    fn process_frame(
        &mut self,
        input: &[f32; FRAME_SIZE],
        output: &mut [f32; FRAME_SIZE],
        cfg: &MicDspSettings,
        version: u64,
    ) {
        self.sync_if_needed(cfg, version);

        if cfg.bypass {
            output.copy_from_slice(input);
            self.last_gate_open = true;
            self.last_gain_reduction_db = 0.0;
            self.deess_gr_db = 0.0;
            return;
        }

        let gain_lin = 10.0_f32.powf(cfg.input_gain_db / 20.0);
        let ai_on = cfg.ai_noise_canceling.enabled;
        let use_deepfilter = ai_on && cfg.ai_noise_canceling.engine != "rnnoise";
        let ai_mix = cfg.ai_noise_canceling.mix.clamp(0.0, 1.0);
        let declick_on =
            ai_on || (cfg.noise_reduction.enabled && cfg.noise_reduction.impact_enabled);

        // --- STAGE 0: Sub-120Hz Transient Shock-Mount (Table Knocks) + Phase-Exact 1st-Order De-Clicker (>1.35 kHz) ---
        // 1st-order RC split @ 1.35 kHz guarantees `low + hi == x` with ZERO Butterworth crossover chirp,
        // while catching BOTH mechanical switch bottom-out clack (1.35-2.8kHz) AND upstroke clicks (>2.8kHz)!
        let mut declicked_buf = [0.0_f32; FRAME_SIZE];
        let shock_alpha = 1.0 - (-2.0 * PI * 120.0 / DSP_SAMPLE_RATE).exp();
        let click_alpha = 1.0 - (-2.0 * PI * 1350.0 / DSP_SAMPLE_RATE).exp();

        for i in 0..FRAME_SIZE {
            let s_in = if input[i].is_finite() { input[i] } else { 0.0 };
            let raw_s = (s_in * gain_lin).clamp(-0.999, 0.999);

            // Part A: <120 Hz sudden-impact shock mount (never blocks speech detection!)
            self.shock_lp_state += shock_alpha * (raw_s - self.shock_lp_state);
            let sub_low = self.shock_lp_state;
            let sub_rest = raw_s - sub_low;
            let sub_abs = sub_low.abs();

            let tf_c = if sub_abs > self.thump_fast_env { 0.03 } else { 0.003 };
            self.thump_fast_env += tf_c * (sub_abs - self.thump_fast_env);

            let capped_sub = sub_abs.min(self.thump_slow_env * 2.5 + 0.0025);
            let ts_c = if capped_sub > self.thump_slow_env { 0.0010 } else { 0.0004 };
            self.thump_slow_env += ts_c * (capped_sub - self.thump_slow_env);

            let shock_over = self.thump_fast_env / (self.thump_slow_env * 3.4 + 0.0035);
            let target_sg = if declick_on && shock_over > 1.0 {
                (1.0 / (shock_over * shock_over)).clamp(0.08, 1.0)
            } else {
                1.0
            };
            let sg_c = if target_sg < self.shock_gain_smooth { 0.08 } else { 0.004 };
            self.shock_gain_smooth += sg_c * (target_sg - self.shock_gain_smooth);

            let s_deshocked = sub_low * self.shock_gain_smooth + sub_rest;

            // Part B: Phase-Exact 1st-Order >1.35 kHz Vowel-Aware De-Clicker
            let v_low = self.click_voicing_lp.process(s_deshocked).abs();
            let vc = if v_low > self.voicing_env { 0.006 } else { 0.0012 };
            self.voicing_env += vc * (v_low - self.voicing_env);

            self.click_lp_state += click_alpha * (s_deshocked - self.click_lp_state);
            let low = self.click_lp_state;
            let hi = s_deshocked - low;
            let hi_abs = hi.abs();

            let fast_c = if hi_abs > self.click_fast_env { 0.09 } else { 0.012 };
            self.click_fast_env += fast_c * (hi_abs - self.click_fast_env);

            let capped_hi = hi_abs.min(self.click_slow_env * 2.3 + 0.0014);
            let slow_c = if capped_hi > self.click_slow_env { 0.0012 } else { 0.0005 };
            self.click_slow_env += slow_c * (capped_hi - self.click_slow_env);

            let ratio_trig = if self.voicing_env > 0.015 { 2.2 } else { 3.4 };
            let over = self.click_fast_env / (self.click_slow_env * ratio_trig + 0.0009);
            let target_cg = if declick_on && over > 1.0 {
                (1.0 / (over * over)).clamp(0.06, 1.0)
            } else {
                1.0
            };
            let cg_c = if target_cg < self.click_gain_smooth { 0.24 } else { 0.022 };
            self.click_gain_smooth += cg_c * (target_cg - self.click_gain_smooth);

            let s_clean = low + hi * self.click_gain_smooth;
            declicked_buf[i] = s_clean;
            self.df_in[[0, i]] = s_clean;
        }

        // --- STAGE 1A: RNNoise VAD + Hush AVX2 Background-Speaker & Room Suppressor (0-6.4 kHz) ---
        // Suppresses kitchen noise, distant speakers, and clicks IN THE FREQUENCY DOMAIN so your
        // continuous voice stays 100% uncut while background sounds underneath you disappear!
        let mut rnn_in = [0.0_f32; FRAME_SIZE];
        let mut rnn_out = [0.0_f32; FRAME_SIZE];
        for i in 0..FRAME_SIZE {
            rnn_in[i] = (declicked_buf[i] * 32767.0).clamp(-32768.0, 32767.0);
        }
        let raw_vad = self.rnnoise.process_frame(&mut rnn_out, &rnn_in);

        let mut raw_prim = raw_vad;
        let mut raw_hush_lsnr = if raw_vad > 0.55 { 10.0 } else { -12.0 };

        let run_hush = ai_on || cfg.noise_gate.speech_only;
        if run_hush {
            if let Some(ref mut hush) = self.hush_stream {
            let mut in_16k = [0.0_f32; 160];
            let mut out_16k = [0.0_f32; 160];
            let mut in_sq = 0.0_f32;
            let mut out_sq = 0.0_f32;
            for k in 0..160 {
                let f0 = self.decim_lpf2.process(self.decim_lpf1.process(declicked_buf[k * 3]));
                let _ = self.decim_lpf2.process(self.decim_lpf1.process(declicked_buf[k * 3 + 1]));
                let _ = self.decim_lpf2.process(self.decim_lpf1.process(declicked_buf[k * 3 + 2]));
                in_16k[k] = f0;
                in_sq += f0 * f0;
            }
            hush.process_frame(&in_16k, &mut out_16k);
            raw_hush_lsnr = hush.lsnr();
            for &y in &out_16k {
                out_sq += y * y;
            }

            let in_rms = (in_sq / 160.0).sqrt();
            let out_rms = (out_sq / 160.0).sqrt();
            let aligned_in_rms = self.prev_hush_in_rms;
            self.prev_hush_in_rms = in_rms;

            let retention = if aligned_in_rms > 0.0005 {
                (out_rms / (aligned_in_rms + 1e-6)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let snr_norm = ((raw_hush_lsnr + 8.0) / 22.0).clamp(0.0, 1.0);
            raw_prim = (retention * 0.65 + snr_norm * 0.35).clamp(0.0, 1.0);
            }
        }

        // --- STAGE 1B: Pristine Single-STFT 48kHz DeepFilterNet3 Audio Path ---
        // (Hush is used strictly as sidechain confidence — never splices 16kHz audio or cuts sustained vowels!)
        let mut clean_buf = [0.0_f32; FRAME_SIZE];
        let mut df_lsnr_cur = -15.0_f32;
        let (aligned_vad, aligned_prim, lsnr_db) =
            if use_deepfilter && self.df_tract.ch > 0 && self.df_tract.hop_size >= FRAME_SIZE {
                if let Ok(lsnr) = self.df_tract.process(self.df_in.view(), self.df_out.view_mut())
                {
                    df_lsnr_cur = lsnr;
                }
                for i in 0..FRAME_SIZE {
                    let s = self.df_out[[0, i]];
                    clean_buf[i] = if s.is_finite() { s } else { 0.0 };
                }
            let av = self.vad_hist[0];
            self.vad_hist = [self.vad_hist[1], raw_vad];
            // Hush already has 10ms internal lookahead -> +10ms = exact 20ms 1:1 alignment with DeepFilterNet3!
            let ap = self.prim_10ms;
            self.prim_10ms = raw_prim;
            let al = self.lsnr_10ms;
            self.lsnr_10ms = raw_hush_lsnr;
            (av, ap, df_lsnr_cur.max(al))
        } else {
            for i in 0..FRAME_SIZE {
                let aligned_raw = self.raw_align_buf[self.raw_align_idx];
                self.raw_align_buf[self.raw_align_idx] = declicked_buf[i];
                self.raw_align_idx = (self.raw_align_idx + 1) % FRAME_SIZE;
                let r_sample = rnn_out[i] / 32767.0;
                clean_buf[i] = if ai_on {
                    aligned_raw * (1.0 - ai_mix) + r_sample * ai_mix
                } else if cfg.noise_reduction.enabled && cfg.noise_reduction.background > 0.01 {
                    let bg = (cfg.noise_reduction.background * 0.88).clamp(0.0, 0.92);
                    aligned_raw * (1.0 - bg) + r_sample * bg
                } else {
                    aligned_raw
                };
            }
            (raw_vad, raw_prim, raw_hush_lsnr)
        };

        self.last_vad_prob = aligned_vad;
        self.last_primary_prob = aligned_prim;
        self.last_lsnr_db = lsnr_db;
        self.primary_prob_smooth += 0.25 * (aligned_prim - self.primary_prob_smooth);

        // Inclusive Primary-Voice Continuity Detector: catches vowels, 'm'/'n' nasals, AND unvoiced 's'/'st'
        // consonants so continuous speaking NEVER drops out, while distant < -42dB room residue is ignored!
        let mut frame_sq = 0.0_f32;
        for &s in &clean_buf {
            frame_sq += s * s;
        }
        let frame_rms_db = 20.0 * ((frame_sq / FRAME_SIZE as f32).sqrt() + 1e-7).log10();

        // Asymmetric Studio Voice Hysteresis:
        //  1) STRICT CLOSE-MIC OPEN (from silence): requires >= -32 dBFS + strong VAD & Hush primary voice,
        //     so distant voices in the kitchen (-35..-48 dBFS), clicks, and table knocks NEVER open the gate!
        //  2) EFFORTLESS CONTINUOUS HOLD (while speaking): once open, refreshes a 300ms conversational bridge
        //     on vowels, 'm'/'n' nasals, AND unvoiced 's'/'t' consonants (>= -36 dBFS) so speech NEVER cuts out!
        let post_floor_db = 20.0 * (self.noise_floor_rms + 1e-7).log10();
        let adaptive_start_db = (post_floor_db + 12.0).clamp(-47.0, -35.0);

        // Require actual AI voice confidence (VAD or Hush Primary-Speaker) to OPEN from silence
        // so loud mechanical keystrokes/clicks with high LSNR can NEVER open the gate!
        let strong_close_voice_start = frame_rms_db >= adaptive_start_db
            && (aligned_vad > 0.42 || aligned_prim > 0.42);

        let continuing_own_speech = self.hysteresis_open
            && frame_rms_db >= (adaptive_start_db - 6.0)
            && (aligned_vad > 0.20 || aligned_prim > 0.22 || df_lsnr_cur > -1.0);

        if strong_close_voice_start || continuing_own_speech {
            self.hysteresis_open = true;
            self.speech_hold_frames = 28; // 280ms seamless phrase bridge — zero mid-sentence voice cutting!
        } else if self.speech_hold_frames > 0 {
            self.speech_hold_frames -= 1;
            if self.speech_hold_frames == 0 && cfg.noise_gate.speech_only {
                self.hysteresis_open = false;
            }
        }
        let speech_active = self.speech_hold_frames > 0;

        for i in 0..FRAME_SIZE {
            let mut s = clean_buf[i];

            // --- STAGE 2: Post-Denoiser 24 dB/oct Linkwitz-Riley Low-Cut HPF (85 Hz) ---
            if cfg.broadcast.low_cut_enabled {
                s = self.lr4_hpf2.process(self.lr4_hpf1.process(s));
            }

            // --- STAGE 3: Smooth Conversational Downward Expander (never chops active speech!) ---
            let vocal_band = self.sc_lpf.process(self.sc_hpf.process(s));
            let abs_vb = vocal_band.abs();
            let env_c = if abs_vb > self.speech_env { 0.015 } else { 0.0010 };
            self.speech_env += env_c * (abs_vb - self.speech_env);

            let env_db = 20.0 * (self.speech_env + 1e-7).log10();

            if aligned_vad > 0.55 && aligned_prim > 0.40 && env_db > -34.0 {
                if env_db > self.near_voice_peak_db {
                    self.near_voice_peak_db += 0.002 * (env_db.min(-6.0) - self.near_voice_peak_db);
                } else {
                    self.near_voice_peak_db -= 0.000004;
                }
                self.near_voice_peak_db = self.near_voice_peak_db.clamp(-28.0, -6.0);
            }

            if !speech_active && env_db < self.near_voice_peak_db - 22.0 {
                self.noise_floor_rms += 0.0005 * (self.speech_env - self.noise_floor_rms);
                self.noise_floor_rms = self.noise_floor_rms.clamp(0.00005, 0.03);
            }

            let floor_db = 20.0 * (self.noise_floor_rms + 1e-7).log10();

            let delayed = self.lookahead_buf[self.lookahead_idx];
            self.lookahead_buf[self.lookahead_idx] = s;
            self.lookahead_idx = (self.lookahead_idx + 1) % LOOKAHEAD_SAMPLES;

            let mut x = delayed;

            if cfg.noise_gate.enabled {
                let open_thresh_db = if cfg.noise_gate.auto_enabled {
                    (floor_db + cfg.noise_gate.auto_offset_db.max(11.0)).clamp(-46.0, -32.0)
                } else {
                    cfg.noise_gate.threshold_db
                };
                let close_thresh_db = open_thresh_db - 6.0;

                if self.hysteresis_open {
                    if env_db < close_thresh_db && !speech_active {
                        self.hysteresis_open = false;
                    }
                } else if env_db >= open_thresh_db || speech_active {
                    if !cfg.noise_gate.speech_only || speech_active {
                        self.hysteresis_open = true;
                    }
                }

                let is_open = if cfg.noise_gate.speech_only {
                    self.hysteresis_open && speech_active
                } else {
                    self.hysteresis_open
                };
                self.last_gate_open = is_open;

                let target_gain = if is_open {
                    1.0
                } else {
                    let under_db = (close_thresh_db - env_db).max(0.5);
                    let exp_atten_db = (under_db * 3.5).min(64.0);
                    10.0_f32.powf(-exp_atten_db / 20.0).max(0.0006)
                };

                let g_coeff = if target_gain > self.gate_gain {
                    1.0 - (-1.0 / (0.0025 * DSP_SAMPLE_RATE)).exp()
                } else {
                    1.0 - (-1.0 / (0.055 * DSP_SAMPLE_RATE)).exp()
                };
                self.gate_gain += g_coeff * (target_gain - self.gate_gain);
                x *= self.gate_gain;
            } else {
                self.last_gate_open = true;
            }

            // --- STAGE 4: Authentic Shure SM7B Dynamic Capsule Voicing + Soft Transformer Warmth ---
            if cfg.broadcast.sm7b_warmth_enabled && cfg.broadcast.warmth_amount > 0.01 {
                let w = cfg.broadcast.warmth_amount.clamp(0.0, 1.0);
                x = self.sm7b_chest.process(x);
                x = self.sm7b_mud.process(x);
                x = self.sm7b_presence.process(x);
                x = self.sm7b_smooth.process(x);
                // Symmetrical odd-harmonic output-transformer warmth (level-compensated, zero static)
                let drive = 1.0 + 0.75 * w;
                x = (x * drive).tanh() / drive.tanh();
            }

            // --- STAGE 5: 10-Band Sonar Parametric EQ (Direct-Form I — crystal clear!) ---
            if cfg.parametric_eq_enabled {
                for bq in &mut self.eq_bands {
                    x = bq.process(x);
                }
            }

            // --- STAGE 6: True Speech-Gated BS.1770 LUFS Auto-Leveler (FREEZES during silence so noise is NEVER boosted!) ---
            let kw = self.k_hpf.process(self.k_shelf.process(x));
            let active_primary_voice =
                self.last_gate_open && speech_active && self.primary_prob_smooth > 0.45;
            if active_primary_voice {
                // ~250ms speech-only loudness integration (never decays to -60 LUFS during pauses!)
                self.k_power_smooth += 0.000085 * (kw * kw - self.k_power_smooth);
            }
            let current_lufs = -0.691 + 10.0 * (self.k_power_smooth.max(1e-10)).log10();
            self.last_lufs = current_lufs;

            if cfg.broadcast.agc_enabled {
                if active_primary_voice && current_lufs > -40.0 {
                    let err_db = (cfg.broadcast.target_lufs - current_lufs).clamp(-8.0, 4.0);
                    let agc_c = if err_db < self.agc_gain_db {
                        1.0 - (-1.0 / (0.080 * DSP_SAMPLE_RATE)).exp()
                    } else {
                        1.0 - (-1.0 / (0.280 * DSP_SAMPLE_RATE)).exp()
                    };
                    self.agc_gain_db += agc_c * (err_db - self.agc_gain_db);
                }
                // Apply positive boost ONLY when gate is open so room noise between words stays at 0 dB!
                let applied_agc_db = if self.agc_gain_db > 0.0 {
                    self.agc_gain_db * self.gate_gain
                } else {
                    self.agc_gain_db
                };
                x *= 10.0_f32.powf(applied_agc_db / 20.0);
            } else {
                self.agc_gain_db = 0.0;
            }

            // --- STAGE 7: Zero-Static Dual-Envelope Broadcast Vocal Compressor ---
            // 1) Eliminates 100Hz frame-boundary zipper static by smoothing compressor gain sample-by-sample!
            // 2) Fast 0.5ms transient catcher tames residual keyboard clicks instead of letting 2ms clicks slip past a 10ms attack!
            // 3) Vocal-envelope-gated makeup (> -32 dBFS only, coordinated with AGC) so quiet gaps & keyboard noise are NEVER boosted!
            if cfg.compressor.enabled && cfg.compressor.amount > 0.01 {
                let amt = cfg.compressor.amount.clamp(0.0, 1.0);
                let thresh_db = -14.0 - amt * 14.0; // -14 dB .. -28 dB
                let ratio = 1.6 + amt * 3.0;        // 1.6:1 .. 4.6:1

                let level = x.abs();
                // Optical vocal body envelope (15ms attack, 150ms release)
                let att = 1.0 - (-1.0 / (0.015 * DSP_SAMPLE_RATE)).exp();
                let rel = 1.0 - (-1.0 / (0.150 * DSP_SAMPLE_RATE)).exp();
                let c = if level > self.comp_env { att } else { rel };
                self.comp_env += c * (level - self.comp_env);

                // Fast 0.5ms transient peak catcher so 2ms keyboard clicks NEVER slip through uncompressed!
                let f_att = 1.0 - (-1.0 / (0.0005 * DSP_SAMPLE_RATE)).exp();
                let f_rel = 1.0 - (-1.0 / (0.025 * DSP_SAMPLE_RATE)).exp();
                let fc = if level > self.comp_fast_peak { f_att } else { f_rel };
                self.comp_fast_peak += fc * (level - self.comp_fast_peak);

                let detect_lin = self.comp_env.max(self.comp_fast_peak * 0.72);
                let comp_db = 20.0 * (detect_lin + 1e-7).log10();
                let body_only_db = 20.0 * (self.comp_env + 1e-7).log10();

                let gr_db = if comp_db > thresh_db {
                    (comp_db - thresh_db) * (1.0 - 1.0 / ratio)
                } else {
                    0.0
                };

                // Only apply makeup gain when sustained vocal body (> -32 dBFS) AND active speech gate are open!
                let vocal_body_gate = ((body_only_db + 33.0) / 11.0).clamp(0.0, 1.0)
                    * self.gate_gain
                    * if speech_active { 1.0 } else { 0.0 };
                let max_makeup = if cfg.broadcast.agc_enabled {
                    amt * 1.0
                } else {
                    amt * 2.8
                };
                let makeup_db = max_makeup * vocal_body_gate;

                let target_comp_gain = 10.0_f32.powf((makeup_db - gr_db) / 20.0);
                let cg_smooth = if target_comp_gain < self.comp_gain_smooth {
                    1.0 - (-1.0 / (0.002 * DSP_SAMPLE_RATE)).exp()
                } else {
                    1.0 - (-1.0 / (0.035 * DSP_SAMPLE_RATE)).exp()
                };
                self.comp_gain_smooth += cg_smooth * (target_comp_gain - self.comp_gain_smooth);

                self.last_gain_reduction_db = gr_db;
                x *= self.comp_gain_smooth;
            } else {
                self.comp_gain_smooth = 1.0;
                self.last_gain_reduction_db = 0.0;
            }

            // --- STAGE 8: Phase-Perfect 1st-Order RC Split-Band dbx-902 Relative De-Esser (6.2 kHz) ---
            // 6.2 kHz split keeps 2.5-4.5 kHz vocal presence/articulation 100% crisp and untouched!
            let deess_alpha = 0.5558_f32; // 1 - exp(-2*pi*6200/48000)
            self.deess_lp_state += deess_alpha * (x - self.deess_lp_state);
            let low_band = self.deess_lp_state;
            let high_band = x - low_band;

            if cfg.broadcast.deesser_enabled && cfg.broadcast.deesser_amount > 0.01 {
                let amt = cfg.broadcast.deesser_amount.clamp(0.0, 1.0);
                let sib_e = high_band.abs();
                let body_e = self.deess_body_bpf.process(low_band).abs();
                self.deess_sib_env += 0.035 * (sib_e - self.deess_sib_env);
                self.deess_body_env += 0.018 * (body_e - self.deess_body_env);

                let sib_db = 20.0 * (self.deess_sib_env + 1e-7).log10();
                let body_db = 20.0 * (self.deess_body_env + 1e-7).log10();
                let diff_db = sib_db - body_db;

                let trigger_db = -4.5 - amt * 9.5;
                let target_cut_db = if sib_db > -50.0 && diff_db > trigger_db {
                    ((diff_db - trigger_db) * (1.1 + 1.5 * amt)).clamp(0.0, 12.0)
                } else {
                    0.0
                };
                let target_g = 10.0_f32.powf(-target_cut_db / 20.0);
                let ds_c = if target_g < self.deess_gain { 0.09 } else { 0.004 };
                self.deess_gain += ds_c * (target_g - self.deess_gain);
                let inst_gr_db = -20.0 * self.deess_gain.clamp(0.1, 1.0).log10();
                if inst_gr_db > self.deess_meter_hold_db {
                    self.deess_meter_hold_db = inst_gr_db;
                } else {
                    self.deess_meter_hold_db *= 0.99985; // ~220ms smooth UI meter hold so you see live dB action!
                }
                self.deess_gr_db = self.deess_meter_hold_db;

                x = low_band + high_band * self.deess_gain;
            } else {
                self.deess_gain = 1.0;
                self.deess_meter_hold_db = 0.0;
                self.deess_gr_db = 0.0;
            }

            // --- STAGE 9: 1.5ms Lookahead True-Peak Limiter (-1.0 dBTP = 0.891) ---
            let ceiling = 0.891_f32;
            let incoming_peak = x.abs();
            let needed_gain = if incoming_peak > ceiling {
                ceiling / incoming_peak
            } else {
                1.0
            };
            let lim_c = if needed_gain < self.limiter_gain {
                1.0 - (-1.0 / (0.0008 * DSP_SAMPLE_RATE)).exp()
            } else {
                1.0 - (-1.0 / (0.060 * DSP_SAMPLE_RATE)).exp()
            };
            self.limiter_gain += lim_c * (needed_gain - self.limiter_gain);

            let lim_delayed = self.lim_buf[self.lim_idx];
            self.lim_buf[self.lim_idx] = x;
            self.lim_idx = (self.lim_idx + 1) % LIMITER_LOOKAHEAD;

            output[i] = (lim_delayed * self.limiter_gain).clamp(-0.95, 0.95);
        }
    }
}

struct LinearResampler {
    ratio: f64,
    pos: f64,
    prev: f32,
    aa_lpf: Biquad,
}

impl LinearResampler {
    fn new(src_rate: u32, dst_rate: u32) -> Self {
        let mut aa_lpf = Biquad::identity();
        if src_rate != dst_rate {
            let min_sr = src_rate.min(dst_rate).max(8000) as f32;
            aa_lpf.update("lowPass", min_sr * 0.43, 0.0, 0.7071, src_rate.max(8000) as f32);
        }
        Self {
            ratio: src_rate as f64 / dst_rate.max(1) as f64,
            pos: 0.0,
            prev: 0.0,
            aa_lpf,
        }
    }

    fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if (self.ratio - 1.0).abs() < 1e-6 {
            out.extend_from_slice(input);
            if let Some(&last) = input.last() {
                self.prev = last;
            }
            return;
        }
        if input.is_empty() {
            return;
        }
        let filtered: Vec<f32> = input.iter().map(|&s| self.aa_lpf.process(s)).collect();
        let len = filtered.len() as f64;
        while self.pos < len {
            let idx = self.pos.floor() as isize;
            let frac = (self.pos - idx as f64) as f32;
            let s0 = if idx <= 0 {
                self.prev
            } else {
                filtered[(idx - 1) as usize]
            };
            let s1 = filtered[(idx.clamp(0, filtered.len() as isize - 1)) as usize];
            out.push(s0 + (s1 - s0) * frac);
            self.pos += self.ratio;
        }
        self.pos -= len;
        self.prev = *filtered.last().unwrap_or(&0.0);
    }
}

/// Smooth bidirectional clock-drift compensation for the decoupled WASAPI output ring buffer.
/// Keeps steady-state output cushion tightly locked (~14ms low-lat / ~24ms safe) using:
/// 1. Silence-Snap: during quiet/gated pauses (<-55 dBFS), instantly snaps any drift back to target_len
///    with zero audible artifact and zero drift-trim penalty.
/// 2. Proportional Resampling: smoothly shrinks (-5/-12 smp) or stretches (+5 smp) active speech frames.
/// 3. Click-Free Hard Ceiling: crossfades over 32 samples if an extreme OS stall ever exceeds hard_cap_len.
/// Returns `true` only if the emergency hard ceiling trimmed excess active speech audio.
fn push_with_drift_compensation(
    q: &mut VecDeque<f32>,
    out_final: &[f32],
    out_sr: usize,
    low_lat: bool,
    frame_peak: f32,
) -> bool {
    let target_len = if low_lat {
        (out_sr * 14 / 1000).max(672) // ~14 ms steady cushion @ 48 kHz
    } else {
        (out_sr * 24 / 1000).max(1152) // ~24 ms steady cushion @ 48 kHz
    };
    let low_water_len = if low_lat {
        (out_sr * 8 / 1000).max(384) // ~8 ms safety floor
    } else {
        (out_sr * 14 / 1000).max(672) // ~14 ms safety floor
    };
    let silence_snap_len = target_len + (out_sr * 2 / 1000).max(96); // +2 ms above target
    let soft_drift_len = target_len + (out_sr * 5 / 1000).max(240); // +5 ms above target (~19ms / ~29ms)
    let fast_drift_len = target_len + (out_sr * 12 / 1000).max(576); // +12 ms above target (~26ms / ~36ms)
    let hard_cap_len = target_len + (out_sr * 20 / 1000).max(960); // ~34 ms / ~44 ms strict ceiling

    // 1. Silence-Snap: on natural speech pauses or gated silence (<-55 dBFS), immediately shed any
    //    accumulated clock drift back to target_len with zero clicks and zero pitch shift.
    if frame_peak < 0.0018 && q.len() > silence_snap_len {
        q.extend(out_final.iter().copied());
        let drop_n = q.len().saturating_sub(target_len);
        for _ in 0..drop_n {
            q.pop_front();
        }
        return false;
    }

    // 2. Proportional bidirectional resampling during active speech
    let resample_delta: isize = if out_final.len() >= 120 {
        if q.len() > fast_drift_len {
            -12 // Fast catch-up (~2.5% rate trim, pulls 10ms drift down in ~400ms)
        } else if q.len() > soft_drift_len {
            -5 // Gentle catch-up (~1.0% rate trim, completely transparent)
        } else if q.len() < low_water_len {
            5 // Gentle stretch (+1.0%, prevents underruns when cable clock runs faster than USB mic)
        } else {
            0
        }
    } else {
        0
    };

    if resample_delta != 0 {
        let target_n = (out_final.len() as isize + resample_delta).max(1) as usize;
        let last_idx = out_final.len() - 1;
        for k in 0..target_n {
            let pos = (k as f64) * (last_idx as f64) / ((target_n - 1).max(1) as f64);
            let i0 = pos.floor() as usize;
            let i1 = (i0 + 1).min(last_idx);
            let frac = (pos - i0 as f64) as f32;
            q.push_back(out_final[i0] + (out_final[i1] - out_final[i0]) * frac);
        }
    } else {
        q.extend(out_final.iter().copied());
    }

    // 3. Emergency hard ceiling with 32-sample linear crossfade at the splice point (zero click!)
    if q.len() > hard_cap_len {
        let anchor = q.front().copied().unwrap_or(0.0);
        let drop_n = q.len().saturating_sub(target_len);
        for _ in 0..drop_n {
            q.pop_front();
        }
        let fade_len = 32.min(q.len());
        for i in 0..fade_len {
            let t = (i + 1) as f32 / (fade_len as f32 + 1.0);
            q[i] = anchor * (1.0 - t) + q[i] * t;
        }
        return true;
    }
    false
}

/// Estimates algorithmic lookahead + STFT framing latency (ms) of the currently active DSP chain.
pub fn estimate_algo_latency_ms(cfg: &MicDspSettings) -> f32 {
    if cfg.bypass {
        return 0.0;
    }
    let lookahead_ms = (LOOKAHEAD_SAMPLES + LIMITER_LOOKAHEAD) as f32 / DSP_SAMPLE_RATE * 1000.0;
    let ai_ms = if cfg.ai_noise_canceling.enabled && cfg.ai_noise_canceling.mix > 0.01 {
        if cfg.ai_noise_canceling.engine.eq_ignore_ascii_case("rnnoise") {
            10.0
        } else {
            20.0 // DeepFilterNet3 STFT overlap window
        }
    } else {
        0.0
    };
    lookahead_ms + ai_ms
}

/// Classifies real-time mic pipeline health for the Live Latency Monitor.
pub fn classify_latency_health(
    running: bool,
    recovering: bool,
    total_ms: f32,
    dsp_frame_ms: f32,
) -> &'static str {
    if recovering {
        return "recovering";
    }
    if !running {
        return "stopped";
    }
    if total_ms >= 95.0 || dsp_frame_ms >= 8.5 {
        "critical"
    } else if total_ms >= 68.0 || dsp_frame_ms >= 6.0 {
        "warn"
    } else {
        "healthy"
    }
}

/// Returns `true` when wall-clock time jumped significantly past a dedicated sleep interval,
/// indicating Windows genuinely resumed from Sleep or Hibernation (never normal OS/game pauses).
pub fn detect_sleep_wake_jump(wall_elapsed_ms: i64, expected_interval_ms: i64) -> bool {
    wall_elapsed_ms - expected_interval_ms >= 8000
}

/// Trims stale excess input samples if a transient OS/game stall backed up the raw queue,
/// ensuring live voice latency snaps straight back instead of drifting seconds behind.
fn trim_stale_input_backlog(q: &mut VecDeque<f32>, in_sr: usize, low_lat: bool) -> usize {
    let max_fresh = if low_lat {
        (in_sr * 30 / 1000).max(1440) // 30 ms trigger
    } else {
        (in_sr * 50 / 1000).max(2400) // 50 ms trigger
    };
    let keep_fresh = if low_lat {
        (in_sr * 12 / 1000).max(576) // snap down to 12 ms
    } else {
        (in_sr * 20 / 1000).max(960) // snap down to 20 ms
    };
    if q.len() > max_fresh {
        let drop_n = q.len().saturating_sub(keep_fresh);
        for _ in 0..drop_n {
            q.pop_front();
        }
        return drop_n;
    }
    0
}

/// Click-free underrun handler for WASAPI output callbacks:
/// smoothly decays toward 0 on emergency OS stalls and crossfades back in over 32 samples (~0.66 ms).
struct OutputUnderrunGuard {
    last_s: f32,
    in_underrun: bool,
    fade_step: u32,
    fade_start: f32,
}

impl OutputUnderrunGuard {
    fn new() -> Self {
        Self {
            last_s: 0.0,
            in_underrun: false,
            fade_step: 32,
            fade_start: 0.0,
        }
    }

    /// Pulls next sample and returns `(sample, entered_new_underrun)`.
    #[inline]
    fn next_sample(&mut self, q: &mut VecDeque<f32>) -> (f32, bool) {
        match q.pop_front() {
            Some(v) => {
                if self.in_underrun {
                    self.in_underrun = false;
                    self.fade_start = self.last_s;
                    self.fade_step = 0;
                }
                let out = if self.fade_step < 32 {
                    self.fade_step += 1;
                    let t = (self.fade_step as f32) / 32.0;
                    self.fade_start + (v - self.fade_start) * t
                } else {
                    v
                };
                self.last_s = out;
                (out, false)
            }
            None => {
                let fresh_underrun = !self.in_underrun;
                self.in_underrun = true;
                self.last_s *= 0.965;
                (self.last_s, fresh_underrun)
            }
        }
    }
}

pub fn load_prebuilt_sonar_presets() -> Vec<SonarMicPreset> {
    let raw = include_str!("sonar_presets.json");
    serde_json::from_str(raw).unwrap_or_default()
}

fn config_file_path() -> PathBuf {
    crate::settings::resolve_config_path("streamer_kit_config.json")
}

pub struct MicEngine {
    pub settings: Arc<Mutex<MicDspSettings>>,
    pub profile: Arc<Mutex<PersistedMicProfile>>,
    pub settings_version: Arc<AtomicU64>,
    pub builtin_presets: Vec<SonarMicPreset>,
    pub ultra_low_latency: Arc<AtomicBool>,
    pub muted: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    desired_running: Arc<AtomicBool>,
    recovering: Arc<AtomicBool>,
    recovery_count: Arc<AtomicU32>,
    last_recovery_reason: Arc<Mutex<String>>,
    last_requested_input: Arc<Mutex<Option<String>>>,
    last_requested_output: Arc<Mutex<Option<String>>>,
    stream_error_flag: Arc<AtomicBool>,
    last_stream_error: Arc<Mutex<Option<String>>>,
    input_callback_ticks: Arc<AtomicU64>,
    output_callback_ticks: Arc<AtomicU64>,
    has_output_stream: Arc<AtomicBool>,
    input_buffer_ms_bits: Arc<AtomicU32>,
    dsp_frame_ms_bits: Arc<AtomicU32>,
    algo_latency_ms_bits: Arc<AtomicU32>,
    output_buffer_ms_bits: Arc<AtomicU32>,
    total_latency_ms_bits: Arc<AtomicU32>,
    underrun_count: Arc<AtomicU32>,
    backlog_trim_count: Arc<AtomicU32>,
    flush_buffers_flag: Arc<AtomicBool>,
    input_db_bits: Arc<AtomicU32>,
    output_db_bits: Arc<AtomicU32>,
    noise_floor_bits: Arc<AtomicU32>,
    gain_reduction_bits: Arc<AtomicU32>,
    deesser_gr_bits: Arc<AtomicU32>,
    agc_gain_bits: Arc<AtomicU32>,
    lufs_bits: Arc<AtomicU32>,
    vad_prob_bits: Arc<AtomicU32>,
    lsnr_db_bits: Arc<AtomicU32>,
    primary_prob_bits: Arc<AtomicU32>,
    gate_open: Arc<AtomicBool>,
    route_status: Arc<Mutex<String>>,
    recording_test: Arc<AtomicBool>,
    playing_test: Arc<AtomicBool>,
    test_clip_48k: Arc<Mutex<Vec<f32>>>,
    stop_tx: Mutex<Option<std::sync::mpsc::Sender<()>>>,
    worker_join: Mutex<Option<std::thread::JoinHandle<()>>>,
    test_play_stop_tx: Mutex<Option<std::sync::mpsc::Sender<()>>>,
    test_play_join: Mutex<Option<std::thread::JoinHandle<()>>>,
    test_play_gen: Arc<AtomicU64>,
    lifecycle_lock: Mutex<()>,
}

impl MicEngine {
    pub fn new() -> Self {
        Self::new_with_latency(true)
    }

    pub fn new_with_latency(ultra_low_latency: bool) -> Self {
        let builtin_presets = load_prebuilt_sonar_presets();
        let default_preset = builtin_presets
            .iter()
            .find(|p| p.name == "Alias Pro - Boom Arm")
            .or_else(|| builtin_presets.first())
            .cloned();

        let default_settings = if let Some(p) = default_preset {
            MicDspSettings {
                bypass: false,
                input_gain_db: 0.0,
                active_preset_id: p.id,
                parametric_eq_enabled: p.parametric_eq_enabled,
                filters: p.filters,
                noise_gate: NoiseGateConfig {
                    enabled: true,
                    auto_enabled: true,
                    speech_only: true,
                    ..p.noise_gate
                },
                compressor: CompressorConfig {
                    enabled: true,
                    amount: 0.30,
                },
                noise_reduction: p.noise_reduction,
                ai_noise_canceling: AiNoiseCancelingConfig {
                    enabled: true,
                    mix: 1.0,
                    engine: "deepfilter".into(),
                    post_filter: true,
                },
                aec_enabled: p.aec_enabled,
                broadcast: BroadcastPolishConfig::default(),
            }
        } else {
            MicDspSettings {
                bypass: false,
                input_gain_db: 0.0,
                active_preset_id: "flat".into(),
                parametric_eq_enabled: true,
                filters: vec![],
                noise_gate: NoiseGateConfig {
                    enabled: true,
                    threshold_db: -34.0,
                    auto_enabled: true,
                    auto_offset_db: 10.0,
                    speech_only: true,
                },
                compressor: CompressorConfig {
                    enabled: true,
                    amount: 0.30,
                },
                noise_reduction: NoiseReductionConfig {
                    enabled: false,
                    background: 0.0,
                    impact_enabled: false,
                    impact: 0.0,
                },
                ai_noise_canceling: AiNoiseCancelingConfig {
                    enabled: true,
                    mix: 1.0,
                    engine: "deepfilter".into(),
                    post_filter: true,
                },
                aec_enabled: false,
                broadcast: BroadcastPolishConfig::default(),
            }
        };

        let loaded_profile: Option<PersistedMicProfile> =
            std::fs::read_to_string(config_file_path())
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok());

        let profile = loaded_profile.unwrap_or_else(|| PersistedMicProfile {
            selected_input: String::new(),
            selected_output: String::new(),
            auto_start_mic: false,
            favorites: vec![
                "Clarity High Pitch".into(),
                "Flat".into(),
                "Alias Pro - Boom Arm".into(),
                "Broadcast Low Pitch".into(),
            ],
            custom_presets: vec![],
            settings: default_settings,
        });

        let settings = profile.settings.clone();

        let engine = Self {
            settings: Arc::new(Mutex::new(settings)),
            profile: Arc::new(Mutex::new(profile)),
            settings_version: Arc::new(AtomicU64::new(1)),
            builtin_presets,
            ultra_low_latency: Arc::new(AtomicBool::new(ultra_low_latency)),
            muted: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
            desired_running: Arc::new(AtomicBool::new(false)),
            recovering: Arc::new(AtomicBool::new(false)),
            recovery_count: Arc::new(AtomicU32::new(0)),
            last_recovery_reason: Arc::new(Mutex::new(String::new())),
            last_requested_input: Arc::new(Mutex::new(None)),
            last_requested_output: Arc::new(Mutex::new(None)),
            stream_error_flag: Arc::new(AtomicBool::new(false)),
            last_stream_error: Arc::new(Mutex::new(None)),
            input_callback_ticks: Arc::new(AtomicU64::new(0)),
            output_callback_ticks: Arc::new(AtomicU64::new(0)),
            has_output_stream: Arc::new(AtomicBool::new(false)),
            input_buffer_ms_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            dsp_frame_ms_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            algo_latency_ms_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            output_buffer_ms_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            total_latency_ms_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            underrun_count: Arc::new(AtomicU32::new(0)),
            backlog_trim_count: Arc::new(AtomicU32::new(0)),
            flush_buffers_flag: Arc::new(AtomicBool::new(false)),
            input_db_bits: Arc::new(AtomicU32::new((-90.0_f32).to_bits())),
            output_db_bits: Arc::new(AtomicU32::new((-90.0_f32).to_bits())),
            noise_floor_bits: Arc::new(AtomicU32::new((-70.0_f32).to_bits())),
            gain_reduction_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            deesser_gr_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            agc_gain_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            lufs_bits: Arc::new(AtomicU32::new((-60.0_f32).to_bits())),
            vad_prob_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            lsnr_db_bits: Arc::new(AtomicU32::new((-15.0_f32).to_bits())),
            primary_prob_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            gate_open: Arc::new(AtomicBool::new(false)),
            route_status: Arc::new(Mutex::new("Stopped".into())),
            recording_test: Arc::new(AtomicBool::new(false)),
            playing_test: Arc::new(AtomicBool::new(false)),
            test_clip_48k: Arc::new(Mutex::new(Vec::new())),
            stop_tx: Mutex::new(None),
            worker_join: Mutex::new(None),
            test_play_stop_tx: Mutex::new(None),
            test_play_join: Mutex::new(None),
            test_play_gen: Arc::new(AtomicU64::new(0)),
            lifecycle_lock: Mutex::new(()),
        };

        engine
    }

    /// Returns `(input_device, output_device)` if `auto_start_mic` is enabled in persisted profile.
    /// Called in `lib.rs::setup()` after `AudioRouter::new()` so startup never blocks or races virtual cables.
    pub fn auto_start_devices(&self) -> Option<(Option<String>, Option<String>)> {
        let prof = self.profile.lock().ok()?;
        if !prof.auto_start_mic {
            return None;
        }
        let in_opt = if prof.selected_input.is_empty() {
            None
        } else {
            Some(prof.selected_input.clone())
        };
        let out_opt =
            if prof.selected_output.is_empty() || prof.selected_output == "None (Metering Only)" {
                None
            } else {
                Some(prof.selected_output.clone())
            };
        Some((in_opt, out_opt))
    }

    pub fn save_to_disk(&self) {
        if let (Ok(mut prof), Ok(s)) = (self.profile.lock(), self.settings.lock()) {
            prof.settings = s.clone();
            if let Err(e) = crate::settings::atomic_write_json(&config_file_path(), &*prof) {
                eprintln!("[StreamerKit] Failed to save mic profile: {e}");
            }
        }
    }

    pub fn all_presets(&self) -> Vec<SonarMicPreset> {
        let mut list = self.builtin_presets.clone();
        if let Ok(prof) = self.profile.lock() {
            list.extend(prof.custom_presets.clone());
        }
        list
    }

    pub fn save_custom_preset(&self, name: String) -> Vec<SonarMicPreset> {
        let s = self
            .settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let id = format!("custom-{}", chrono::Utc::now().timestamp_millis());
        let preset = SonarMicPreset {
            id: id.clone(),
            name,
            parametric_eq_enabled: s.parametric_eq_enabled,
            filters: s.filters.clone(),
            noise_gate: s.noise_gate.clone(),
            compressor: s.compressor.clone(),
            noise_reduction: s.noise_reduction.clone(),
            ai_noise_canceling: s.ai_noise_canceling.clone(),
            aec_enabled: s.aec_enabled,
            is_custom: true,
        };
        if let Ok(mut prof) = self.profile.lock() {
            prof.custom_presets.push(preset);
        }
        if let Ok(mut g) = self.settings.lock() {
            g.active_preset_id = id;
        }
        self.settings_version.fetch_add(1, Ordering::SeqCst);
        self.save_to_disk();
        self.all_presets()
    }

    pub fn update_profile_prefs(
        &self,
        selected_input: String,
        selected_output: String,
        auto_start_mic: bool,
        favorites: Vec<String>,
    ) {
        if let Ok(mut prof) = self.profile.lock() {
            prof.selected_input = selected_input;
            prof.selected_output = selected_output;
            prof.auto_start_mic = auto_start_mic;
            prof.favorites = favorites;
        }
        self.save_to_disk();
    }

    pub fn get_profile(&self) -> PersistedMicProfile {
        self.profile
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn import_profile(&self, next: PersistedMicProfile) {
        if let Ok(mut s) = self.settings.lock() {
            *s = next.settings.clone();
        }
        if let Ok(mut p) = self.profile.lock() {
            *p = next;
        }
        self.settings_version.fetch_add(1, Ordering::SeqCst);
        self.save_to_disk();
    }

    pub fn update_settings(&self, next: MicDspSettings) -> MicDspSettings {
        self.update_settings_with_persist(next, true)
    }

    pub fn update_settings_with_persist(
        &self,
        next: MicDspSettings,
        persist: bool,
    ) -> MicDspSettings {
        if let Ok(mut g) = self.settings.lock() {
            *g = next.clone();
        }
        self.settings_version.fetch_add(1, Ordering::SeqCst);
        if persist {
            self.save_to_disk();
        }
        next
    }

    pub fn apply_preset(&self, preset_id: &str) -> Option<MicDspSettings> {
        let preset = self.all_presets().into_iter().find(|p| p.id == preset_id)?;
        let updated = {
            let mut s = self.settings.lock().unwrap_or_else(|e| e.into_inner());
            s.active_preset_id = preset.id;
            s.parametric_eq_enabled = preset.parametric_eq_enabled;
            s.filters = preset.filters;
            s.aec_enabled = preset.aec_enabled;
            if preset.is_custom {
                s.noise_gate = preset.noise_gate;
                s.compressor = preset.compressor;
                s.noise_reduction = preset.noise_reduction;
                s.ai_noise_canceling = preset.ai_noise_canceling;
            }
            s.clone()
        };
        self.settings_version.fetch_add(1, Ordering::SeqCst);
        self.save_to_disk();
        Some(updated)
    }

    pub fn list_input_devices() -> Vec<AudioDeviceInfo> {
        let host = cpal::default_host();
        let default_name = host
            .default_input_device()
            .and_then(|d| d.name().ok())
            .unwrap_or_default();
        host.input_devices()
            .map(|devs| {
                devs.filter_map(|d| {
                    let name = d.name().ok()?;
                    Some(AudioDeviceInfo {
                        is_default: name == default_name,
                        name,
                    })
                })
                .collect()
            })
            .unwrap_or_default()
    }

    pub fn list_output_devices() -> Vec<AudioDeviceInfo> {
        let host = cpal::default_host();
        let default_name = host
            .default_output_device()
            .and_then(|d| d.name().ok())
            .unwrap_or_default();
        host.output_devices()
            .map(|devs| {
                devs.filter_map(|d| {
                    let name = d.name().ok()?;
                    Some(AudioDeviceInfo {
                        is_default: name == default_name,
                        name,
                    })
                })
                .collect()
            })
            .unwrap_or_default()
    }

    pub fn set_muted(&self, m: bool) -> bool {
        self.muted.store(m, Ordering::SeqCst);
        m
    }

    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }

    pub fn is_voice_active(&self) -> bool {
        self.running.load(Ordering::Relaxed)
            && !self.muted.load(Ordering::Relaxed)
            && self.gate_open.load(Ordering::Relaxed)
            && f32::from_bits(self.vad_prob_bits.load(Ordering::Relaxed)) > 0.42
    }

    pub fn get_meters(&self) -> MicMeterSnapshot {
        let clip_len = self.test_clip_48k.lock().map(|v| v.len()).unwrap_or(0);
        let is_running = self.running.load(Ordering::Relaxed);
        let is_recovering = self.recovering.load(Ordering::Relaxed);
        let lat_in = if is_running {
            f32::from_bits(self.input_buffer_ms_bits.load(Ordering::Relaxed))
        } else {
            0.0
        };
        let lat_dsp = if is_running {
            f32::from_bits(self.dsp_frame_ms_bits.load(Ordering::Relaxed))
        } else {
            0.0
        };
        let lat_algo = if is_running {
            f32::from_bits(self.algo_latency_ms_bits.load(Ordering::Relaxed))
        } else {
            0.0
        };
        let lat_out = if is_running {
            f32::from_bits(self.output_buffer_ms_bits.load(Ordering::Relaxed))
        } else {
            0.0
        };
        let lat_total = if is_running {
            f32::from_bits(self.total_latency_ms_bits.load(Ordering::Relaxed))
        } else {
            0.0
        };
        let health = classify_latency_health(is_running, is_recovering, lat_total, lat_dsp);

        MicMeterSnapshot {
            running: is_running,
            muted: self.muted.load(Ordering::Relaxed),
            input_db: f32::from_bits(self.input_db_bits.load(Ordering::Relaxed)),
            output_db: f32::from_bits(self.output_db_bits.load(Ordering::Relaxed)),
            noise_floor_db: f32::from_bits(self.noise_floor_bits.load(Ordering::Relaxed)),
            gate_open: self.gate_open.load(Ordering::Relaxed),
            gain_reduction_db: f32::from_bits(self.gain_reduction_bits.load(Ordering::Relaxed)),
            deesser_gr_db: f32::from_bits(self.deesser_gr_bits.load(Ordering::Relaxed)),
            agc_gain_db: f32::from_bits(self.agc_gain_bits.load(Ordering::Relaxed)),
            lufs_short: f32::from_bits(self.lufs_bits.load(Ordering::Relaxed)),
            vad_prob: f32::from_bits(self.vad_prob_bits.load(Ordering::Relaxed)),
            lsnr_db: f32::from_bits(self.lsnr_db_bits.load(Ordering::Relaxed)),
            primary_speaker_prob: f32::from_bits(self.primary_prob_bits.load(Ordering::Relaxed)),
            recording_test: self.recording_test.load(Ordering::Relaxed),
            playing_test: self.playing_test.load(Ordering::Relaxed),
            has_test_clip: clip_len > 4800,
            test_clip_secs: clip_len as f32 / DSP_SAMPLE_RATE,
            route_status: self.route_status.lock().map(|g| g.clone()).unwrap_or_default(),
            latency_total_ms: lat_total,
            latency_input_ms: lat_in,
            latency_dsp_ms: lat_dsp,
            latency_algo_ms: lat_algo,
            latency_output_ms: lat_out,
            latency_health: health.to_string(),
            underrun_count: self.underrun_count.load(Ordering::Relaxed),
            backlog_trim_count: self.backlog_trim_count.load(Ordering::Relaxed),
            recovering: is_recovering,
            recovery_count: self.recovery_count.load(Ordering::Relaxed),
            last_recovery_reason: self
                .last_recovery_reason
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default(),
        }
    }

    pub fn start_test_record(&self) -> Result<(), String> {
        if !self.running.load(Ordering::Relaxed) {
            return Err("Start the Mic Engine first before recording a test clip.".into());
        }
        self.stop_test_playback();
        if let Ok(mut clip) = self.test_clip_48k.lock() {
            clip.clear();
        }
        self.recording_test.store(true, Ordering::SeqCst);
        Ok(())
    }

    pub fn stop_test_record(&self) {
        self.recording_test.store(false, Ordering::SeqCst);
    }

    pub fn stop_test_playback(&self) {
        self.test_play_gen.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut tx) = self.test_play_stop_tx.lock() {
            if let Some(sender) = tx.take() {
                let _ = sender.send(());
            }
        }
        if let Ok(mut j) = self.test_play_join.lock() {
            if let Some(handle) = j.take() {
                let _ = handle.join();
            }
        }
        self.playing_test.store(false, Ordering::SeqCst);
    }

    /// Decoupled Test Playback: dedicated DSP producer thread feeds a deep ring buffer so WASAPI never crackles!
    pub fn toggle_test_playback(&self) -> Result<bool, String> {
        if self.playing_test.load(Ordering::Relaxed) {
            self.stop_test_playback();
            return Ok(false);
        }
        // Ensure any previous finished/stopping playback thread is fully joined first
        self.stop_test_playback();
        self.recording_test.store(false, Ordering::SeqCst);
        let clip_copy = self
            .test_clip_48k
            .lock()
            .map(|v| v.clone())
            .unwrap_or_default();
        if clip_copy.len() < FRAME_SIZE {
            return Err("Record a short test clip first using the red Record button.".into());
        }

        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let my_gen = self.test_play_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let play_gen_arc = self.test_play_gen.clone();

        let settings = self.settings.clone();
        let settings_version = self.settings_version.clone();
        let playing_flag = self.playing_test.clone();
        let out_bits = self.output_db_bits.clone();
        let gr_bits = self.gain_reduction_bits.clone();
        let ds_bits = self.deesser_gr_bits.clone();
        let agc_bits = self.agc_gain_bits.clone();
        let lufs_bits = self.lufs_bits.clone();
        let vad_bits = self.vad_prob_bits.clone();
        let lsnr_bits = self.lsnr_db_bits.clone();
        let prim_bits = self.primary_prob_bits.clone();
        let gate_open = self.gate_open.clone();

        let join_handle = std::thread::spawn(move || {
            let host = cpal::default_host();
            let Some(out_dev) = host.default_output_device() else {
                let _ = ready_tx.send(Err("No default speakers/headphones found".into()));
                return;
            };
            let Ok(out_cfg) = out_dev.default_output_config() else {
                let _ = ready_tx.send(Err("Failed to read default output config".into()));
                return;
            };

            let out_sr = out_cfg.sample_rate().0;
            let out_ch = out_cfg.channels() as usize;
            let fmt = out_cfg.sample_format();

            let out_ring: Arc<Mutex<VecDeque<f32>>> =
                Arc::new(Mutex::new(VecDeque::with_capacity(24000)));
            let out_ring_cb = out_ring.clone();
            let stop_dsp = Arc::new(AtomicBool::new(false));
            let stop_dsp_worker = stop_dsp.clone();

            // Dedicated DSP Producer Thread for Test Loopback (keeps WASAPI callback 100% tiny & glitch-free!)
            let dsp_join_handle = std::thread::spawn(move || {
                let mut dsp = MicDspProcessor::new();
                let mut resampler = LinearResampler::new(48000, out_sr);
                let mut cursor: usize = 0;
                while !stop_dsp_worker.load(Ordering::Relaxed) {
                    let q_len = out_ring.lock().map(|q| q.len()).unwrap_or(0);
                    if q_len > 9600 {
                        std::thread::sleep(std::time::Duration::from_millis(4));
                        continue;
                    }
                    let mut frame_in = [0.0_f32; FRAME_SIZE];
                    for s in &mut frame_in {
                        *s = clip_copy[cursor];
                        cursor = (cursor + 1) % clip_copy.len();
                    }
                    let mut frame_out = [0.0_f32; FRAME_SIZE];
                    let cfg = settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let ver = settings_version.load(Ordering::Relaxed);
                    dsp.process_frame(&frame_in, &mut frame_out, &cfg, ver);

                    let mut pk = 0.0_f32;
                    for &s in &frame_out {
                        pk = pk.max(s.abs());
                    }
                    out_bits.store((20.0 * (pk + 1e-6).log10()).to_bits(), Ordering::Relaxed);
                    gr_bits.store(dsp.last_gain_reduction_db.to_bits(), Ordering::Relaxed);
                    ds_bits.store(dsp.deess_gr_db.to_bits(), Ordering::Relaxed);
                    agc_bits.store(dsp.agc_gain_db.to_bits(), Ordering::Relaxed);
                    lufs_bits.store(dsp.last_lufs.to_bits(), Ordering::Relaxed);
                    vad_bits.store(dsp.last_vad_prob.to_bits(), Ordering::Relaxed);
                    lsnr_bits.store(dsp.last_lsnr_db.to_bits(), Ordering::Relaxed);
                    prim_bits.store(dsp.last_primary_prob.to_bits(), Ordering::Relaxed);
                    gate_open.store(dsp.last_gate_open, Ordering::Relaxed);

                    let mut resampled = Vec::with_capacity(FRAME_SIZE + 64);
                    resampler.process(&frame_out, &mut resampled);
                    if let Ok(mut q) = out_ring.lock() {
                        q.extend(resampled);
                    }
                }
            });

            let stream = match fmt {
                SampleFormat::F32 => out_dev.build_output_stream(
                    &out_cfg.into(),
                    move |data: &mut [f32], _| {
                        if let Ok(mut q) = out_ring_cb.lock() {
                            for frame in data.chunks_mut(out_ch.max(1)) {
                                let s = q.pop_front().unwrap_or(0.0);
                                for ch in frame.iter_mut() {
                                    *ch = s;
                                }
                            }
                        } else {
                            data.fill(0.0);
                        }
                    },
                    |e| eprintln!("Test playback error: {e}"),
                    None,
                ),
                SampleFormat::I16 => out_dev.build_output_stream(
                    &out_cfg.into(),
                    move |data: &mut [i16], _| {
                        if let Ok(mut q) = out_ring_cb.lock() {
                            for frame in data.chunks_mut(out_ch.max(1)) {
                                let s = (q.pop_front().unwrap_or(0.0) * 32767.0)
                                    .clamp(-32768.0, 32767.0)
                                    as i16;
                                for ch in frame.iter_mut() {
                                    *ch = s;
                                }
                            }
                        } else {
                            data.fill(0);
                        }
                    },
                    |e| eprintln!("Test playback error: {e}"),
                    None,
                ),
                _ => {
                    stop_dsp.store(true, Ordering::SeqCst);
                    let _ = dsp_join_handle.join();
                    let _ = ready_tx.send(Err(format!("Unsupported output format: {fmt:?}")));
                    return;
                }
            };

            let stream = match stream {
                Ok(s) => s,
                Err(e) => {
                    stop_dsp.store(true, Ordering::SeqCst);
                    let _ = dsp_join_handle.join();
                    let _ = ready_tx.send(Err(format!("Test playback failed: {e}")));
                    return;
                }
            };
            if let Err(e) = stream.play() {
                stop_dsp.store(true, Ordering::SeqCst);
                let _ = dsp_join_handle.join();
                let _ = ready_tx.send(Err(format!("Test playback start failed: {e}")));
                return;
            }
            playing_flag.store(true, Ordering::SeqCst);
            let _ = ready_tx.send(Ok(()));
            let _ = rx.recv();
            stop_dsp.store(true, Ordering::SeqCst);
            drop(stream);
            let _ = dsp_join_handle.join();
            if play_gen_arc.load(Ordering::SeqCst) == my_gen {
                playing_flag.store(false, Ordering::SeqCst);
            }
        });

        let res = ready_rx
            .recv()
            .unwrap_or_else(|_| Err("Test playback thread exited".into()));
        if res.is_ok() {
            if let Ok(mut g) = self.test_play_stop_tx.lock() {
                *g = Some(tx);
            }
            if let Ok(mut j) = self.test_play_join.lock() {
                *j = Some(join_handle);
            }
            Ok(true)
        } else {
            let _ = join_handle.join();
            Err(res.unwrap_err())
        }
    }

    fn stop_unlocked(&self) {
        self.stop_test_record();
        self.stop_test_playback();
        if let Ok(mut tx) = self.stop_tx.lock() {
            if let Some(sender) = tx.take() {
                let _ = sender.send(());
            }
        }
        if let Ok(mut j) = self.worker_join.lock() {
            if let Some(handle) = j.take() {
                let _ = handle.join();
            }
        }
        self.running.store(false, Ordering::Relaxed);
        self.has_output_stream.store(false, Ordering::Relaxed);
        self.input_buffer_ms_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
        self.dsp_frame_ms_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
        self.algo_latency_ms_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
        self.output_buffer_ms_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
        self.total_latency_ms_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
        if let Ok(mut st) = self.route_status.lock() {
            *st = "Stopped".into();
        }
    }

    pub fn stop(&self) {
        let _lifecycle = self.lifecycle_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.stop_unlocked();
    }

    /// Explicit user-requested stop: disables auto-recovery until the user starts the mic again.
    pub fn set_user_stopped(&self) {
        let _lifecycle = self.lifecycle_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.desired_running.store(false, Ordering::SeqCst);
        self.recovering.store(false, Ordering::SeqCst);
        self.stream_error_flag.store(false, Ordering::SeqCst);
        self.stop_unlocked();
    }

    /// Tears down a dead/stalled stream while keeping `desired_running = true` so the watchdog recovers it.
    pub fn stop_for_recovery(&self, reason: &str) {
        let _lifecycle = self.lifecycle_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.recovering.store(true, Ordering::SeqCst);
        self.stop_unlocked();
        if let Ok(mut st) = self.route_status.lock() {
            *st = format!("Auto-recovering: {reason}");
        }
    }

    /// Cleanly tears down a faulted hardware stream when auto-recovery is disabled so UI accurately shows stopped/faulted.
    pub fn mark_stream_faulted(&self, reason: &str) {
        let _lifecycle = self.lifecycle_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.desired_running.store(false, Ordering::SeqCst);
        self.recovering.store(false, Ordering::SeqCst);
        self.stop_unlocked();
        if let Ok(mut st) = self.route_status.lock() {
            *st = format!("Fault: {reason}");
        }
    }

    pub fn wants_running(&self) -> bool {
        self.desired_running.load(Ordering::Relaxed)
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn is_recovering(&self) -> bool {
        self.recovering.load(Ordering::Relaxed)
    }

    pub fn mark_recovering(&self, active: bool, status_msg: Option<&str>) {
        self.recovering.store(active, Ordering::SeqCst);
        if let Some(msg) = status_msg {
            if let Ok(mut st) = self.route_status.lock() {
                *st = msg.to_string();
            }
        }
    }

    pub fn take_stream_fault(&self) -> Option<String> {
        if self.stream_error_flag.swap(false, Ordering::SeqCst) {
            let msg = self
                .last_stream_error
                .lock()
                .ok()
                .and_then(|mut g| g.take())
                .unwrap_or_else(|| "Audio stream interrupted".into());
            Some(msg)
        } else {
            None
        }
    }

    pub fn audio_heartbeat_ticks(&self) -> (u64, u64, bool) {
        (
            self.input_callback_ticks.load(Ordering::Relaxed),
            self.output_callback_ticks.load(Ordering::Relaxed),
            self.has_output_stream.load(Ordering::Relaxed),
        )
    }

    pub fn requested_devices(&self) -> (Option<String>, Option<String>) {
        let inp = self
            .last_requested_input
            .lock()
            .ok()
            .and_then(|g| g.clone());
        let outp = self
            .last_requested_output
            .lock()
            .ok()
            .and_then(|g| g.clone());
        (inp, outp)
    }

    pub fn reset_health_counters(&self) {
        self.underrun_count.store(0, Ordering::Relaxed);
        self.backlog_trim_count.store(0, Ordering::Relaxed);
    }

    pub fn recovery_count(&self) -> u32 {
        self.recovery_count.load(Ordering::Relaxed)
    }

    /// Attempts to reconnect the user's exact requested mic & output cable after sleep/wake or USB hot-plug.
    /// If the user's pinned USB mic is still unplugged, returns `Err` without falling back to a wrong mic.
    pub fn attempt_auto_recovery(&self, reason: &str) -> Result<String, String> {
        if !self.wants_running() {
            self.recovering.store(false, Ordering::SeqCst);
            return Err("Mic engine is stopped by user".into());
        }

        let (req_in, req_out) = self.requested_devices();

        if let Some(ref pinned_in) = req_in {
            let available_ins = Self::list_input_devices();
            if !available_ins.iter().any(|d| d.name == *pinned_in) {
                let wait_msg = format!("Waiting for '{pinned_in}' to reconnect...");
                self.mark_recovering(true, Some(&wait_msg));
                return Err(wait_msg);
            }
        } else if Self::list_input_devices().is_empty() {
            let wait_msg = "Waiting for an audio input device...".to_string();
            self.mark_recovering(true, Some(&wait_msg));
            return Err(wait_msg);
        }

        if let Some(ref pinned_out) = req_out {
            if pinned_out != "None (Metering Only)" {
                let available_outs = Self::list_output_devices();
                if !available_outs.iter().any(|d| d.name == *pinned_out) {
                    let wait_msg = format!("Waiting for output '{pinned_out}' to reconnect...");
                    self.mark_recovering(true, Some(&wait_msg));
                    return Err(wait_msg);
                }
            }
        }

        self.mark_recovering(true, Some(&format!("Reconnecting mic ({reason})...")));
        match self.start(req_in, req_out) {
            Ok(()) => {
                self.recovering.store(false, Ordering::SeqCst);
                self.recovery_count.fetch_add(1, Ordering::Relaxed);
                let msg = format!("Recovered mic automatically ({reason})");
                if let Ok(mut r) = self.last_recovery_reason.lock() {
                    *r = msg.clone();
                }
                Ok(msg)
            }
            Err(e) => {
                self.mark_recovering(true, Some(&format!("Retrying mic recovery: {e}")));
                Err(e)
            }
        }
    }

    pub fn set_ultra_low_latency(&self, enabled: bool) {
        self.ultra_low_latency.store(enabled, Ordering::SeqCst);
    }

    /// Requests a live, non-destructive flush of any stale queued audio samples in the DSP & output rings.
    /// Keeps WASAPI streams 100% running with zero mic shutdown and zero dropout.
    pub fn flush_live_buffers(&self) {
        if self.running.load(Ordering::Relaxed) {
            self.flush_buffers_flag.store(true, Ordering::SeqCst);
        }
    }

    pub fn start(&self, input_name: Option<String>, output_name: Option<String>) -> Result<(), String> {
        let _lifecycle = self.lifecycle_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.stop_unlocked();
        self.desired_running.store(true, Ordering::SeqCst);
        self.stream_error_flag.store(false, Ordering::SeqCst);
        if let Ok(mut e) = self.last_stream_error.lock() {
            *e = None;
        }
        if let Ok(mut ri) = self.last_requested_input.lock() {
            *ri = input_name.clone();
        }
        if let Ok(mut ro) = self.last_requested_output.lock() {
            *ro = output_name.clone();
        }
        self.input_callback_ticks.store(0, Ordering::Relaxed);
        self.output_callback_ticks.store(0, Ordering::Relaxed);

        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();

        let settings = self.settings.clone();
        let settings_version = self.settings_version.clone();
        let low_lat_flag = self.ultra_low_latency.clone();
        let muted_flag = self.muted.clone();
        let running = self.running.clone();
        let has_out_stream_flag = self.has_output_stream.clone();
        let stream_err_flag = self.stream_error_flag.clone();
        let last_stream_err = self.last_stream_error.clone();
        let in_ticks_arc = self.input_callback_ticks.clone();
        let out_ticks_arc = self.output_callback_ticks.clone();
        let in_buf_ms_bits = self.input_buffer_ms_bits.clone();
        let dsp_ms_bits = self.dsp_frame_ms_bits.clone();
        let algo_ms_bits = self.algo_latency_ms_bits.clone();
        let out_buf_ms_bits = self.output_buffer_ms_bits.clone();
        let total_lat_ms_bits = self.total_latency_ms_bits.clone();
        let underrun_cnt_arc = self.underrun_count.clone();
        let backlog_trim_arc = self.backlog_trim_count.clone();
        let flush_flag_dsp = self.flush_buffers_flag.clone();
        self.flush_buffers_flag.store(false, Ordering::SeqCst);
        let in_bits = self.input_db_bits.clone();
        let out_bits = self.output_db_bits.clone();
        let floor_bits = self.noise_floor_bits.clone();
        let gr_bits = self.gain_reduction_bits.clone();
        let ds_bits = self.deesser_gr_bits.clone();
        let agc_bits = self.agc_gain_bits.clone();
        let lufs_bits = self.lufs_bits.clone();
        let vad_bits = self.vad_prob_bits.clone();
        let lsnr_bits = self.lsnr_db_bits.clone();
        let prim_bits = self.primary_prob_bits.clone();
        let gate_open = self.gate_open.clone();
        let route_status = self.route_status.clone();
        let recording_test = self.recording_test.clone();
        let test_clip_48k = self.test_clip_48k.clone();

        let join_handle = std::thread::spawn(move || {
            let host = cpal::default_host();

            let in_dev = if let Some(ref name) = input_name {
                host.input_devices()
                    .ok()
                    .and_then(|mut ds| ds.find(|d| d.name().ok().as_deref() == Some(name.as_str())))
                    .or_else(|| host.default_input_device())
            } else {
                host.default_input_device()
            };

            let Some(in_dev) = in_dev else {
                let _ = ready_tx.send(Err("No input microphone device found".into()));
                return;
            };
            let in_dev_name = in_dev.name().unwrap_or_else(|_| "Mic".into());

            let in_cfg = match in_dev.default_input_config() {
                Ok(c) => c,
                Err(e) => {
                    let _ = ready_tx.send(Err(format!("Input config error: {e}")));
                    return;
                }
            };

            let in_sr = in_cfg.sample_rate().0;
            let in_ch = in_cfg.channels() as usize;
            let in_fmt = in_cfg.sample_format();

            let wanted_out = output_name
                .as_deref()
                .filter(|n| !n.is_empty() && *n != "None (Metering Only)");

            let out_setup = if let Some(out_name) = wanted_out {
                // Auto-sync virtual cables (especially bit-perfect VB-Audio Hi-Fi Cable / "Stream Audio")
                // so Render & Capture endpoints run at identical 48 kHz stereo before opening WASAPI output.
                if let Ok(true) = crate::router::cable::ensure_virtual_cable_matched_48k(out_name) {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
                let out_dev = host
                    .output_devices()
                    .ok()
                    .and_then(|mut ds| ds.find(|d| d.name().ok().as_deref() == Some(out_name)));
                match out_dev {
                    Some(dev) => match dev.default_output_config() {
                        Ok(cfg) => Some((dev, cfg, out_name.to_string())),
                        Err(e) => {
                            let _ = ready_tx
                                .send(Err(format!("Failed to open output '{out_name}': {e}")));
                            return;
                        }
                    },
                    None => {
                        let _ = ready_tx.send(Err(format!("Output device '{out_name}' not found")));
                        return;
                    }
                }
            } else {
                None
            };

            let out_sr = out_setup
                .as_ref()
                .map(|(_, c, _)| c.sample_rate().0)
                .unwrap_or(48000);
            let out_setup_exists = out_setup.is_some();

            // DECOUPLED REAL-TIME ARCHITECTURE:
            // WASAPI Input Callback -> raw_in_queue -> Dedicated DSP Thread -> out_ring -> WASAPI Output Callback!
            // Neither WASAPI callback EVER waits on neural nets or EQ!
            let raw_pair: Arc<(Mutex<VecDeque<f32>>, Condvar)> =
                Arc::new((Mutex::new(VecDeque::with_capacity(24000)), Condvar::new()));
            let raw_pair_in = raw_pair.clone();
            let raw_pair_dsp = raw_pair.clone();

            let out_ring: Arc<Mutex<VecDeque<f32>>> =
                Arc::new(Mutex::new(VecDeque::with_capacity(24000)));
            let out_ring_dsp = out_ring.clone();

            let stop_worker = Arc::new(AtomicBool::new(false));
            let stop_worker_dsp = stop_worker.clone();
            let low_lat_dsp = low_lat_flag.clone();
            let (dsp_ready_tx, dsp_ready_rx) = std::sync::mpsc::channel::<()>();

            // Spawn Dedicated Real-Time DSP Worker Thread (boosted priority + pre-warmed BEFORE WASAPI starts!)
            let dsp_worker = std::thread::spawn(move || {
                boost_realtime_audio_thread();
                let mut in_resampler = LinearResampler::new(in_sr, 48000);
                let mut out_resampler = LinearResampler::new(48000, out_sr);
                let mut dsp = MicDspProcessor::new();

                // Pre-warm DeepFilterNet3 + Hush + RNNoise with 3 silent frames so startup never stalls!
                let mut cached_ver = settings_version.load(Ordering::Relaxed);
                let mut cfg_snapshot = settings
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                let silent_in = [0.0_f32; FRAME_SIZE];
                let mut silent_out = [0.0_f32; FRAME_SIZE];
                for _ in 0..3 {
                    dsp.process_frame(&silent_in, &mut silent_out, &cfg_snapshot, cached_ver);
                }

                let _ = dsp_ready_tx.send(());
                let mut accum_48k: VecDeque<f32> = VecDeque::with_capacity(2048);
                let mut chunk_tmp: Vec<f32> = Vec::with_capacity(1024);
                let mut buf_48k: Vec<f32> = Vec::with_capacity(1152);
                let mut out_48k_all: Vec<f32> = Vec::with_capacity(2048);
                let mut out_final: Vec<f32> = Vec::with_capacity(2176);
                let mut dsp_ms_ema: f32 = 1.0;
                let has_out_device = out_setup_exists;

                while !stop_worker_dsp.load(Ordering::Relaxed) {
                    chunk_tmp.clear();
                    let low_lat = low_lat_dsp.load(Ordering::Relaxed);
                    let raw_in_depth_samples: usize;
                    let do_flush: bool;
                    {
                        let (lock, cvar) = &*raw_pair_dsp;
                        let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
                        while q.is_empty()
                            && !flush_flag_dsp.load(Ordering::Relaxed)
                            && !stop_worker_dsp.load(Ordering::Relaxed)
                        {
                            let (guard, _) = cvar
                                .wait_timeout(q, std::time::Duration::from_millis(12))
                                .unwrap_or_else(|e| e.into_inner());
                            q = guard;
                        }
                        do_flush = flush_flag_dsp.swap(false, Ordering::SeqCst);
                        if do_flush {
                            let keep_in = ((in_sr as usize) * 10 / 1000).max(480);
                            if q.len() > keep_in {
                                let drop_n = q.len() - keep_in;
                                for _ in 0..drop_n {
                                    q.pop_front();
                                }
                                backlog_trim_arc.fetch_add(1, Ordering::Relaxed);
                            }
                        }

                        // Snap back to live audio if an OS/game stall ever backed up raw input!
                        if trim_stale_input_backlog(&mut q, in_sr as usize, low_lat) > 0 {
                            backlog_trim_arc.fetch_add(1, Ordering::Relaxed);
                        }
                        raw_in_depth_samples = q.len();
                        while let Some(s) = q.pop_front() {
                            chunk_tmp.push(s);
                            if chunk_tmp.len() >= 960 {
                                break;
                            }
                        }
                    }

                    // Non-destructive live buffer flush (e.g. after Windows wake):
                    // runs outside raw_pair_dsp lock so the WASAPI input callback is never stalled.
                    if do_flush {
                        if accum_48k.len() > FRAME_SIZE {
                            let drop_a = accum_48k.len() - FRAME_SIZE;
                            for _ in 0..drop_a {
                                accum_48k.pop_front();
                            }
                        }
                        if let Ok(mut oq) = out_ring_dsp.lock() {
                            let keep_out = if low_lat {
                                ((out_sr as usize) * 14 / 1000).max(672)
                            } else {
                                ((out_sr as usize) * 24 / 1000).max(1152)
                            };
                            if oq.len() > keep_out {
                                let anchor = oq.front().copied().unwrap_or(0.0);
                                let drop_o = oq.len() - keep_out;
                                for _ in 0..drop_o {
                                    oq.pop_front();
                                }
                                let fade_len = 32.min(oq.len());
                                for i in 0..fade_len {
                                    let t = (i + 1) as f32 / (fade_len as f32 + 1.0);
                                    oq[i] = anchor * (1.0 - t) + oq[i] * t;
                                }
                            }
                        }
                    }

                    if chunk_tmp.is_empty() {
                        continue;
                    }

                    let mut in_peak = 0.0_f32;
                    for &s in &chunk_tmp {
                        in_peak = in_peak.max(s.abs());
                    }
                    in_bits.store((20.0 * (in_peak + 1e-6).log10()).to_bits(), Ordering::Relaxed);

                    buf_48k.clear();
                    in_resampler.process(&chunk_tmp, &mut buf_48k);

                    if recording_test.load(Ordering::Relaxed) {
                        if let Ok(mut clip) = test_clip_48k.lock() {
                            if clip.len() < 48000 * 12 {
                                clip.extend_from_slice(&buf_48k);
                            } else {
                                recording_test.store(false, Ordering::SeqCst);
                            }
                        }
                    }

                    accum_48k.extend(buf_48k.iter().copied());
                    // Prevent unbounded accumulation inside the 48kHz staging buffer
                    let max_accum = FRAME_SIZE * 3;
                    if accum_48k.len() > max_accum {
                        let drop_n = accum_48k.len() - FRAME_SIZE;
                        for _ in 0..drop_n {
                            accum_48k.pop_front();
                        }
                        backlog_trim_arc.fetch_add(1, Ordering::Relaxed);
                    }

                    let ver = settings_version.load(Ordering::Relaxed);
                    if ver != cached_ver {
                        cfg_snapshot = settings
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        cached_ver = ver;
                    }

                    out_48k_all.clear();
                    let mut out_peak = 0.0_f32;
                    let is_muted = muted_flag.load(Ordering::Relaxed);

                    while accum_48k.len() >= FRAME_SIZE {
                        let mut frame_in = [0.0_f32; FRAME_SIZE];
                        for s in &mut frame_in {
                            *s = accum_48k.pop_front().unwrap_or(0.0);
                        }
                        let mut frame_out = [0.0_f32; FRAME_SIZE];
                        let t0 = std::time::Instant::now();
                        dsp.process_frame(&frame_in, &mut frame_out, &cfg_snapshot, ver);
                        let frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
                        dsp_ms_ema = dsp_ms_ema * 0.80 + frame_ms * 0.20;
                        if is_muted {
                            frame_out.fill(0.0);
                        }
                        for &s in &frame_out {
                            out_peak = out_peak.max(s.abs());
                        }
                        out_48k_all.extend_from_slice(&frame_out);
                    }

                    if !out_48k_all.is_empty() {
                        out_bits
                            .store((20.0 * (out_peak + 1e-6).log10()).to_bits(), Ordering::Relaxed);
                        floor_bits.store(
                            (20.0 * (dsp.noise_floor_rms + 1e-6).log10()).to_bits(),
                            Ordering::Relaxed,
                        );
                        gr_bits.store(dsp.last_gain_reduction_db.to_bits(), Ordering::Relaxed);
                        ds_bits.store(dsp.deess_gr_db.to_bits(), Ordering::Relaxed);
                        agc_bits.store(dsp.agc_gain_db.to_bits(), Ordering::Relaxed);
                        lufs_bits.store(dsp.last_lufs.to_bits(), Ordering::Relaxed);
                        vad_bits.store(dsp.last_vad_prob.to_bits(), Ordering::Relaxed);
                        lsnr_bits.store(dsp.last_lsnr_db.to_bits(), Ordering::Relaxed);
                        prim_bits.store(dsp.last_primary_prob.to_bits(), Ordering::Relaxed);
                        gate_open.store(dsp.last_gate_open, Ordering::Relaxed);

                        out_final.clear();
                        out_resampler.process(&out_48k_all, &mut out_final);

                        let mut out_ring_ms = 0.0_f32;
                        if let Ok(mut q) = out_ring_dsp.lock() {
                            if push_with_drift_compensation(
                                &mut q,
                                &out_final,
                                out_sr as usize,
                                low_lat,
                                out_peak,
                            ) {
                                backlog_trim_arc.fetch_add(1, Ordering::Relaxed);
                            }
                            if has_out_device {
                                // Measure true sawtooth midpoint depth (not post-push peak) for accurate latency telemetry
                                let mid_samples = q.len().saturating_sub(out_final.len() / 2);
                                out_ring_ms =
                                    (mid_samples as f32 / (out_sr.max(8000) as f32)) * 1000.0;
                            }
                        }

                        let in_buf_ms = (raw_in_depth_samples as f32 / (in_sr.max(8000) as f32))
                            * 1000.0
                            + (accum_48k.len() as f32 / DSP_SAMPLE_RATE) * 1000.0;
                        let algo_ms = estimate_algo_latency_ms(&cfg_snapshot);
                        let total_ms = in_buf_ms + dsp_ms_ema + algo_ms + out_ring_ms;

                        in_buf_ms_bits.store(in_buf_ms.to_bits(), Ordering::Relaxed);
                        dsp_ms_bits.store(dsp_ms_ema.to_bits(), Ordering::Relaxed);
                        algo_ms_bits.store(algo_ms.to_bits(), Ordering::Relaxed);
                        out_buf_ms_bits.store(out_ring_ms.to_bits(), Ordering::Relaxed);
                        total_lat_ms_bits.store(total_ms.to_bits(), Ordering::Relaxed);
                    }
                }
            });

            // Wait until DeepFilterNet3 + Hush models are fully loaded & warmed up BEFORE starting WASAPI!
            let _ = dsp_ready_rx.recv();

            // Pre-fill output ring with tight ~14ms (or ~24ms) steady cushion
            if let Ok(mut q) = out_ring.lock() {
                let low_lat = low_lat_flag.load(Ordering::Relaxed);
                let prefill = if low_lat {
                    ((out_sr as usize) * 14 / 1000).clamp(672, 1440)
                } else {
                    ((out_sr as usize) * 24 / 1000).clamp(1152, 2400)
                };
                q.resize(prefill, 0.0);
            }

            // CRITICAL FIX: ALWAYS use WASAPI's native double/triple-buffered shared-mode BufferSize::Default!
            // Passing BufferSize::Fixed(240..480) forced hnsBufferDuration == 10ms (single-buffered DMA race
            // with audiodg.exe), which caused continuous static AND dropped STFT frames while speaking!
            let make_stream_cfg =
                |sup: &cpal::SupportedStreamConfig, _use_fixed: bool| -> cpal::StreamConfig {
                    sup.clone().into()
                };

            let want_low_lat = low_lat_flag.load(Ordering::Relaxed);
            // Tightly bounded raw input cap (45ms low-lat / 75ms safe) so input can NEVER accumulate delay!
            let max_raw_in = if want_low_lat {
                ((in_sr as usize) * 45 / 1000).max(2160)
            } else {
                ((in_sr as usize) * 75 / 1000).max(3600)
            };

            let in_err_flag = stream_err_flag.clone();
            let in_err_msg = last_stream_err.clone();
            let in_ticks_cb = in_ticks_arc.clone();

            let in_stream = match in_fmt {
                SampleFormat::F32 => {
                    let pair = raw_pair_in.clone();
                    in_dev.build_input_stream(
                        &make_stream_cfg(&in_cfg, want_low_lat),
                        move |data: &[f32], _| {
                            in_ticks_cb.fetch_add(1, Ordering::Relaxed);
                            let (lock, cvar) = &*pair;
                            if let Ok(mut q) = lock.lock() {
                                for frame in data.chunks(in_ch.max(1)) {
                                    if q.len() >= max_raw_in {
                                        q.pop_front();
                                    }
                                    q.push_back(frame[0]);
                                }
                                cvar.notify_one();
                            }
                        },
                        move |err| {
                            eprintln!("Mic input error: {err}");
                            if let Ok(mut m) = in_err_msg.lock() {
                                *m = Some(format!("Mic input lost: {err}"));
                            }
                            in_err_flag.store(true, Ordering::SeqCst);
                        },
                        None,
                    )
                }
                SampleFormat::I16 => {
                    let pair = raw_pair_in.clone();
                    in_dev.build_input_stream(
                        &make_stream_cfg(&in_cfg, want_low_lat),
                        move |data: &[i16], _| {
                            in_ticks_cb.fetch_add(1, Ordering::Relaxed);
                            let (lock, cvar) = &*pair;
                            if let Ok(mut q) = lock.lock() {
                                for frame in data.chunks(in_ch.max(1)) {
                                    if q.len() >= max_raw_in {
                                        q.pop_front();
                                    }
                                    q.push_back(frame[0] as f32 / 32768.0);
                                }
                                cvar.notify_one();
                            }
                        },
                        move |err| {
                            eprintln!("Mic input error: {err}");
                            if let Ok(mut m) = in_err_msg.lock() {
                                *m = Some(format!("Mic input lost: {err}"));
                            }
                            in_err_flag.store(true, Ordering::SeqCst);
                        },
                        None,
                    )
                }
                SampleFormat::I32 => {
                    let pair = raw_pair_in.clone();
                    in_dev.build_input_stream(
                        &make_stream_cfg(&in_cfg, want_low_lat),
                        move |data: &[i32], _| {
                            in_ticks_cb.fetch_add(1, Ordering::Relaxed);
                            let (lock, cvar) = &*pair;
                            if let Ok(mut q) = lock.lock() {
                                for frame in data.chunks(in_ch.max(1)) {
                                    if q.len() >= max_raw_in {
                                        q.pop_front();
                                    }
                                    q.push_back((frame[0] as f64 / 2_147_483_648.0) as f32);
                                }
                                cvar.notify_one();
                            }
                        },
                        move |err| {
                            eprintln!("Mic input error: {err}");
                            if let Ok(mut m) = in_err_msg.lock() {
                                *m = Some(format!("Mic input lost: {err}"));
                            }
                            in_err_flag.store(true, Ordering::SeqCst);
                        },
                        None,
                    )
                }
                SampleFormat::U16 => {
                    let pair = raw_pair_in.clone();
                    in_dev.build_input_stream(
                        &make_stream_cfg(&in_cfg, want_low_lat),
                        move |data: &[u16], _| {
                            in_ticks_cb.fetch_add(1, Ordering::Relaxed);
                            let (lock, cvar) = &*pair;
                            if let Ok(mut q) = lock.lock() {
                                for frame in data.chunks(in_ch.max(1)) {
                                    if q.len() >= max_raw_in {
                                        q.pop_front();
                                    }
                                    q.push_back((frame[0] as f32 - 32768.0) / 32768.0);
                                }
                                cvar.notify_one();
                            }
                        },
                        move |err| {
                            eprintln!("Mic input error: {err}");
                            if let Ok(mut m) = in_err_msg.lock() {
                                *m = Some(format!("Mic input lost: {err}"));
                            }
                            in_err_flag.store(true, Ordering::SeqCst);
                        },
                        None,
                    )
                }
                other => {
                    stop_worker.store(true, Ordering::SeqCst);
                    raw_pair.1.notify_all();
                    let _ = dsp_worker.join();
                    let _ =
                        ready_tx.send(Err(format!("Unsupported mic sample format: {other:?}")));
                    return;
                }
            };

            let in_stream = match in_stream {
                Ok(s) => s,
                Err(e) => {
                    stop_worker.store(true, Ordering::SeqCst);
                    raw_pair.1.notify_all();
                    let _ = dsp_worker.join();
                    let _ = ready_tx.send(Err(format!("Failed to open mic stream: {e}")));
                    return;
                }
            };

            let mut out_label = "Metering Only".to_string();
            let out_stream = if let Some((out_dev, out_cfg, out_name)) = out_setup {
                let out_ch = out_cfg.channels() as usize;
                let out_fmt = out_cfg.sample_format();
                out_label = format!("{out_name} ({out_sr} Hz {out_fmt:?})");
                let ring_out = out_ring.clone();
                let out_err_flag = stream_err_flag.clone();
                let out_err_msg = last_stream_err.clone();
                let out_ticks_cb = out_ticks_arc.clone();
                let underrun_cb = underrun_cnt_arc.clone();

                let built = match out_fmt {
                    SampleFormat::F32 => {
                        let r1 = ring_out.clone();
                        let t1 = out_ticks_cb.clone();
                        let u1 = underrun_cb.clone();
                        let ef1 = out_err_flag.clone();
                        let em1 = out_err_msg.clone();
                        let mut guard1 = OutputUnderrunGuard::new();
                        let primary = out_dev.build_output_stream(
                            &make_stream_cfg(&out_cfg, want_low_lat),
                            move |data: &mut [f32], _| {
                                t1.fetch_add(1, Ordering::Relaxed);
                                if let Ok(mut q) = r1.lock() {
                                    for frame in data.chunks_mut(out_ch.max(1)) {
                                        let (s, ur) = guard1.next_sample(&mut q);
                                        if ur {
                                            u1.fetch_add(1, Ordering::Relaxed);
                                        }
                                        for ch in frame.iter_mut() {
                                            *ch = s;
                                        }
                                    }
                                } else {
                                    data.fill(0.0);
                                }
                            },
                            move |err| {
                                eprintln!("Mic output error: {err}");
                                if let Ok(mut m) = em1.lock() {
                                    *m = Some(format!("Mic output lost: {err}"));
                                }
                                ef1.store(true, Ordering::SeqCst);
                            },
                            None,
                        );
                        primary.or_else(|_| {
                            let r2 = ring_out;
                            let mut guard2 = OutputUnderrunGuard::new();
                            out_dev.build_output_stream(
                                &make_stream_cfg(&out_cfg, false),
                                move |data: &mut [f32], _| {
                                    out_ticks_cb.fetch_add(1, Ordering::Relaxed);
                                    if let Ok(mut q) = r2.lock() {
                                        for frame in data.chunks_mut(out_ch.max(1)) {
                                            let (s, ur) = guard2.next_sample(&mut q);
                                            if ur {
                                                underrun_cb.fetch_add(1, Ordering::Relaxed);
                                            }
                                            for ch in frame.iter_mut() {
                                                *ch = s;
                                            }
                                        }
                                    } else {
                                        data.fill(0.0);
                                    }
                                },
                                move |err| {
                                    eprintln!("Mic output error: {err}");
                                    if let Ok(mut m) = out_err_msg.lock() {
                                        *m = Some(format!("Mic output lost: {err}"));
                                    }
                                    out_err_flag.store(true, Ordering::SeqCst);
                                },
                                None,
                            )
                        })
                    }
                    SampleFormat::I16 => {
                        let r1 = ring_out.clone();
                        let t1 = out_ticks_cb.clone();
                        let u1 = underrun_cb.clone();
                        let ef1 = out_err_flag.clone();
                        let em1 = out_err_msg.clone();
                        let mut guard1 = OutputUnderrunGuard::new();
                        let primary = out_dev.build_output_stream(
                            &make_stream_cfg(&out_cfg, want_low_lat),
                            move |data: &mut [i16], _| {
                                t1.fetch_add(1, Ordering::Relaxed);
                                if let Ok(mut q) = r1.lock() {
                                    for frame in data.chunks_mut(out_ch.max(1)) {
                                        let (fv, ur) = guard1.next_sample(&mut q);
                                        if ur {
                                            u1.fetch_add(1, Ordering::Relaxed);
                                        }
                                        let s = (fv * 32767.0).clamp(-32768.0, 32767.0) as i16;
                                        for ch in frame.iter_mut() {
                                            *ch = s;
                                        }
                                    }
                                } else {
                                    data.fill(0);
                                }
                            },
                            move |err| {
                                eprintln!("Mic output error: {err}");
                                if let Ok(mut m) = em1.lock() {
                                    *m = Some(format!("Mic output lost: {err}"));
                                }
                                ef1.store(true, Ordering::SeqCst);
                            },
                            None,
                        );
                        primary.or_else(|_| {
                            let r2 = ring_out;
                            let mut guard2 = OutputUnderrunGuard::new();
                            out_dev.build_output_stream(
                                &make_stream_cfg(&out_cfg, false),
                                move |data: &mut [i16], _| {
                                    out_ticks_cb.fetch_add(1, Ordering::Relaxed);
                                    if let Ok(mut q) = r2.lock() {
                                        for frame in data.chunks_mut(out_ch.max(1)) {
                                            let (fv, ur) = guard2.next_sample(&mut q);
                                            if ur {
                                                underrun_cb.fetch_add(1, Ordering::Relaxed);
                                            }
                                            let s = (fv * 32767.0).clamp(-32768.0, 32767.0) as i16;
                                            for ch in frame.iter_mut() {
                                                *ch = s;
                                            }
                                        }
                                    } else {
                                        data.fill(0);
                                    }
                                },
                                move |err| {
                                    eprintln!("Mic output error: {err}");
                                    if let Ok(mut m) = out_err_msg.lock() {
                                        *m = Some(format!("Mic output lost: {err}"));
                                    }
                                    out_err_flag.store(true, Ordering::SeqCst);
                                },
                                None,
                            )
                        })
                    }
                    SampleFormat::I32 => {
                        let r1 = ring_out;
                        let mut guard1 = OutputUnderrunGuard::new();
                        out_dev.build_output_stream(
                            &make_stream_cfg(&out_cfg, want_low_lat),
                            move |data: &mut [i32], _| {
                                out_ticks_cb.fetch_add(1, Ordering::Relaxed);
                                if let Ok(mut q) = r1.lock() {
                                    for frame in data.chunks_mut(out_ch.max(1)) {
                                        let (fv, ur) = guard1.next_sample(&mut q);
                                        if ur {
                                            underrun_cb.fetch_add(1, Ordering::Relaxed);
                                        }
                                        let s = (fv as f64 * 2_147_483_647.0)
                                            .clamp(-2_147_483_648.0, 2_147_483_647.0)
                                            as i32;
                                        for ch in frame.iter_mut() {
                                            *ch = s;
                                        }
                                    }
                                } else {
                                    data.fill(0);
                                }
                            },
                            move |err| {
                                eprintln!("Mic output error: {err}");
                                if let Ok(mut m) = out_err_msg.lock() {
                                    *m = Some(format!("Mic output lost: {err}"));
                                }
                                out_err_flag.store(true, Ordering::SeqCst);
                            },
                            None,
                        )
                    }
                    SampleFormat::U16 => {
                        let r1 = ring_out;
                        let mut guard1 = OutputUnderrunGuard::new();
                        out_dev.build_output_stream(
                            &make_stream_cfg(&out_cfg, want_low_lat),
                            move |data: &mut [u16], _| {
                                out_ticks_cb.fetch_add(1, Ordering::Relaxed);
                                if let Ok(mut q) = r1.lock() {
                                    for frame in data.chunks_mut(out_ch.max(1)) {
                                        let (fv, ur) = guard1.next_sample(&mut q);
                                        if ur {
                                            underrun_cb.fetch_add(1, Ordering::Relaxed);
                                        }
                                        let s = ((fv * 32767.0) + 32768.0)
                                            .clamp(0.0, 65535.0)
                                            as u16;
                                        for ch in frame.iter_mut() {
                                            *ch = s;
                                        }
                                    }
                                } else {
                                    data.fill(32768);
                                }
                            },
                            move |err| {
                                eprintln!("Mic output error: {err}");
                                if let Ok(mut m) = out_err_msg.lock() {
                                    *m = Some(format!("Mic output lost: {err}"));
                                }
                                out_err_flag.store(true, Ordering::SeqCst);
                            },
                            None,
                        )
                    }
                    other => {
                        stop_worker.store(true, Ordering::SeqCst);
                        raw_pair.1.notify_all();
                        drop(in_stream);
                        let _ = dsp_worker.join();
                        let _ = ready_tx
                            .send(Err(format!("Unsupported output format: {other:?}")));
                        return;
                    }
                };
                match built {
                    Ok(s) => Some(s),
                    Err(e) => {
                        stop_worker.store(true, Ordering::SeqCst);
                        raw_pair.1.notify_all();
                        drop(in_stream);
                        let _ = dsp_worker.join();
                        let _ = ready_tx
                            .send(Err(format!("Failed to open output stream '{out_name}': {e}")));
                        return;
                    }
                }
            } else {
                None
            };

            if let Err(e) = in_stream.play() {
                stop_worker.store(true, Ordering::SeqCst);
                raw_pair.1.notify_all();
                drop(in_stream);
                drop(out_stream);
                let _ = dsp_worker.join();
                let _ = ready_tx.send(Err(format!("Failed to start mic capture: {e}")));
                return;
            }
            if let Some(ref os) = out_stream {
                if let Err(e) = os.play() {
                    stop_worker.store(true, Ordering::SeqCst);
                    raw_pair.1.notify_all();
                    drop(in_stream);
                    drop(out_stream);
                    let _ = dsp_worker.join();
                    let _ = ready_tx.send(Err(format!("Failed to start output playback: {e}")));
                    return;
                }
            }

            let hush_tag = if Hush::is_accelerated() {
                "Hush-AVX2"
            } else {
                "Hush"
            };
            if let Ok(mut st) = route_status.lock() {
                *st = format!(
                    "{in_dev_name} ({in_sr} Hz) → Dedicated Thread [DeepFilterNet3+RNNoise+{hush_tag}] → {out_label}"
                );
            }
            has_out_stream_flag.store(out_stream.is_some(), Ordering::SeqCst);
            running.store(true, Ordering::Relaxed);
            let _ = ready_tx.send(Ok(()));

            let _ = rx.recv();
            stop_worker.store(true, Ordering::SeqCst);
            raw_pair.1.notify_all();
            drop(in_stream);
            drop(out_stream);
            let _ = dsp_worker.join();
            has_out_stream_flag.store(false, Ordering::SeqCst);
            running.store(false, Ordering::Relaxed);
        });

        let res = ready_rx
            .recv()
            .unwrap_or_else(|_| Err("Audio thread exited unexpectedly".into()));
        if res.is_ok() {
            self.recovering.store(false, Ordering::SeqCst);
            if let Ok(mut guard) = self.stop_tx.lock() {
                *guard = Some(tx);
            }
            if let Ok(mut jg) = self.worker_join.lock() {
                *jg = Some(join_handle);
            }
        } else {
            if !self.recovering.load(Ordering::Relaxed) {
                self.desired_running.store(false, Ordering::SeqCst);
            }
            let _ = join_handle.join();
        }
        res
    }
}

#[cfg(test)]
mod dsp_probe {
    use super::*;

    #[test]
    fn measure_frame_time_and_continuous_speech_isolation() {
        let mut dsp = MicDspProcessor::new();
        let engine = MicEngine::new();
        let mut cfg = engine.settings.lock().unwrap().clone();
        cfg.broadcast.deesser_enabled = true;
        cfg.broadcast.deesser_amount = 0.55;
        cfg.broadcast.sm7b_warmth_enabled = true;
        cfg.broadcast.warmth_amount = 0.60;
        cfg.broadcast.agc_enabled = true;
        cfg.broadcast.target_lufs = -16.0;

        let n_frames = 340; // 3.4 seconds
        let mut total_ms = 0.0_f64;
        let mut max_ms = 0.0_f64;
        let mut gap_noise_in_sq = 0.0_f64;
        let mut gap_noise_out_sq = 0.0_f64;
        let mut gap_samples = 0usize;
        let mut max_deess_gr = 0.0_f32;

        let mut min_speech_gate_gain = 1.0_f32;
        let mut voice_phase = 0.0_f32;
        // Klatt-style two-formant vocal tract filters (F1=520Hz, F2=1480Hz) so DeepFilterNet3 recognizes realistic human vowels!
        let mut f1_bq = Biquad::identity();
        f1_bq.update("bandPass", 520.0, 0.0, 2.2, 48000.0);
        let mut f2_bq = Biquad::identity();
        f2_bq.update("bandPass", 1480.0, 0.0, 2.8, 48000.0);

        let mut sib_bpf = Biquad::identity();
        sib_bpf.update("bandPass", 6800.0, 0.0, 1.4, 48000.0);

        for f in 0..n_frames {
            let mut in_noisy = [0.0_f32; FRAME_SIZE];
            let speaking_sentence = f < 200;
            let word_on = speaking_sentence && ((f % 40) < 26);
            for i in 0..FRAME_SIZE {
                let idx = f * FRAME_SIZE + i;
                let t = idx as f32 / 48000.0;
                let f0 = 132.0 + 10.0 * (2.0 * PI * 3.2 * t).sin();
                voice_phase += f0 / 48000.0;
                if voice_phase >= 1.0 {
                    voice_phase -= 1.0;
                }
                let rng = ((idx.wrapping_mul(1664525).wrapping_add(1013904223) >> 15) & 0x7fff)
                    as f32
                    / 16384.0
                    - 1.0;
                // Rosenberg glottal pulse source -> vocal-tract formant resonators
                let glottal = (2.0 * PI * voice_phase).sin()
                    + 0.65 * (4.0 * PI * voice_phase).sin()
                    + 0.45 * (6.0 * PI * voice_phase).sin()
                    + 0.30 * (8.0 * PI * voice_phase).sin()
                    + 0.20 * (10.0 * PI * voice_phase).sin()
                    + 0.15 * (12.0 * PI * voice_phase).sin();
                let shaped_vowel =
                    0.35 * glottal + 1.4 * f1_bq.process(glottal) + 0.9 * f2_bq.process(glottal);
                let fric_s = sib_bpf.process(rng);

                let voice = if word_on {
                    if (f % 40) >= 22 {
                        // Realistic broadband 6.8kHz 'sss' fricative + soft vocal tail
                        0.05 * shaped_vowel + 0.45 * fric_s
                    } else {
                        0.22 * shaped_vowel
                    }
                } else {
                    0.0
                };

                // Broadband kitchen fan/clatter (-36 dBFS) + mechanical keyboard clicks (-12 dBFS) + 95Hz table knock
                let kitchen = 0.014 * rng;
                let c_phase = idx % 9600;
                let click = if c_phase < 96 {
                    let env = (-(c_phase as f32) / 24.0).exp();
                    let n = ((idx.wrapping_mul(1103515245).wrapping_add(12345) >> 16) & 0x7fff)
                        as f32
                        / 16384.0
                        - 1.0;
                    0.24 * env * n
                } else {
                    0.0
                };
                let knock = if f == 275 || f == 276 {
                    let k_idx = (f - 275) * FRAME_SIZE + i;
                    0.40 * (-(k_idx as f32) / 280.0).exp() * (2.0 * PI * 95.0 * t).sin()
                } else {
                    0.0
                };

                let bg = kitchen + click + knock;
                if f >= 255 {
                    gap_noise_in_sq += (bg as f64).powi(2);
                    gap_samples += 1;
                }
                in_noisy[i] = (voice + bg).clamp(-0.99, 0.99);
            }

            let mut out_n = [0.0_f32; FRAME_SIZE];
            let t0 = std::time::Instant::now();
            dsp.process_frame(&in_noisy, &mut out_n, &cfg, 1);
            let dt = t0.elapsed().as_secs_f64() * 1000.0;
            if f >= 25 && f < 200 {
                // Once first word starts (after 30ms STFT latency), gate MUST stay 100% open across whole sentence!
                min_speech_gate_gain = min_speech_gate_gain.min(dsp.gate_gain);
            }
            if f >= 20 {
                total_ms += dt;
                max_ms = max_ms.max(dt);
                max_deess_gr = max_deess_gr.max(dsp.deess_gr_db);
            }
            if f >= 258 {
                for &s in &out_n {
                    gap_noise_out_sq += (s as f64).powi(2);
                }
            }
        }

        let in_gap_db = 10.0 * (gap_noise_in_sq / gap_samples.max(1) as f64 + 1e-12).log10();
        let out_gap_db = 10.0 * (gap_noise_out_sq / gap_samples.max(1) as f64 + 1e-12).log10();
        println!(
            "VERIFIED CONTINUITY: avg={:.2}ms | min_gate_during_speech={:.3} (1.000 = zero voice cutout!) | Non-speech kitchen+click+knock: {:.1} -> {:.1} dBFS ({:.1} dB sup) | De-Esser: -{:.1} dB | AGC: {:+.1} dB",
            total_ms / (n_frames - 20) as f64,
            min_speech_gate_gain,
            in_gap_db,
            out_gap_db,
            in_gap_db - out_gap_db,
            max_deess_gr,
            dsp.agc_gain_db,
        );
        assert!(
            min_speech_gate_gain > 0.95,
            "Voice was cut out during continuous speech! min_speech_gate_gain={min_speech_gate_gain}"
        );
        assert!(max_deess_gr > 1.5, "De-Esser must actively attenuate sibilants!");
        assert!((in_gap_db - out_gap_db) > 35.0, "Must suppress kitchen/click/knock by >35 dB!");
    }

    #[test]
    fn bidirectional_clock_drift_prevents_underrun_and_overflow() {
        let mut q = VecDeque::with_capacity(8192);
        q.resize(672, 0.0); // 14ms initial cushion at 48kHz
        let frame: Vec<f32> = (0..480)
            .map(|i| (2.0 * PI * 440.0 * i as f32 / 48000.0).sin() * 0.5)
            .collect();

        // Simulate a virtual cable clock running 0.2% faster (481 samples pulled per 480 produced)
        let mut min_len = q.len();
        for _ in 0..2000 {
            push_with_drift_compensation(&mut q, &frame, 48000, true, 0.5);
            for _ in 0..481 {
                assert!(q.pop_front().is_some(), "Ring buffer must NEVER underrun!");
            }
            min_len = min_len.min(q.len());
        }
        assert!(
            min_len >= 240,
            "Bidirectional drift stretch must keep safety cushion alive; min_len={min_len}"
        );

        // Verify Silence-Snap zeros out excess drift immediately during quiet pauses with zero hard-cap trim
        let mut drifted = VecDeque::from(vec![0.0_f32; 1400]); // ~29ms drifted buffer
        let silent_frame = vec![0.0_f32; 480];
        let hard_trimmed = push_with_drift_compensation(&mut drifted, &silent_frame, 48000, true, 0.0);
        assert!(!hard_trimmed, "Silence-snap must not count as a hard-cap trim");
        assert_eq!(
            drifted.len(),
            672,
            "Silence-snap must reset output ring cleanly back to 14ms target (672 samples)"
        );

        // Simulate an emergency stall underrun and verify smooth 32-sample crossfade (no step click)
        let mut guard = OutputUnderrunGuard::new();
        let mut empty = VecDeque::new();
        let (_, entered_first) = guard.next_sample(&mut empty);
        let (_, entered_second) = guard.next_sample(&mut empty);
        assert!(entered_first, "First empty pull must count as fresh underrun event");
        assert!(!entered_second, "Consecutive empty pulls in same stall must not double-count");
        let mut resumed = VecDeque::from(vec![0.8_f32; 64]);
        let (first_resumed, ur_resumed) = guard.next_sample(&mut resumed);
        assert!(!ur_resumed);
        assert!(
            first_resumed.abs() < 0.05,
            "Underrun exit must ramp smoothly instead of jumping to 0.8 (got {first_resumed})"
        );

        // Verify stale input backlog trims immediately back to 12ms (never stays 1-2s behind)
        let mut stale_in: VecDeque<f32> = VecDeque::from(vec![0.1_f32; 48000]); // 1.0s stall
        let dropped = trim_stale_input_backlog(&mut stale_in, 48000, true);
        assert!(dropped > 40000, "Must shed stale 1s backlog immediately");
        assert!(
            stale_in.len() <= 576,
            "Fresh input tail must snap back to <=12ms, got {}",
            stale_in.len()
        );
    }

    #[test]
    fn latency_health_and_sleep_wake_helpers_work() {
        let engine = MicEngine::new();
        let mut cfg = engine.settings.lock().unwrap().clone();
        cfg.bypass = false;
        cfg.ai_noise_canceling.enabled = true;
        cfg.ai_noise_canceling.mix = 1.0;
        cfg.ai_noise_canceling.engine = "deepfilter".into();
        assert!((estimate_algo_latency_ms(&cfg) - 23.0).abs() < 0.2);

        cfg.ai_noise_canceling.engine = "rnnoise".into();
        assert!((estimate_algo_latency_ms(&cfg) - 13.0).abs() < 0.2);

        cfg.bypass = true;
        assert_eq!(estimate_algo_latency_ms(&cfg), 0.0);

        assert_eq!(classify_latency_health(false, false, 0.0, 0.0), "stopped");
        assert_eq!(classify_latency_health(false, true, 0.0, 0.0), "recovering");
        assert_eq!(classify_latency_health(true, false, 48.0, 2.2), "healthy");
        assert_eq!(classify_latency_health(true, false, 72.0, 2.2), "warn");
        assert_eq!(classify_latency_health(true, false, 45.0, 6.5), "warn");
        assert_eq!(classify_latency_health(true, false, 102.0, 2.5), "critical");
        assert_eq!(classify_latency_health(true, false, 45.0, 9.0), "critical");

        assert!(!detect_sleep_wake_jump(520, 500));
        assert!(!detect_sleep_wake_jump(4500, 500));
        assert!(detect_sleep_wake_jump(9200, 500));
    }
}
