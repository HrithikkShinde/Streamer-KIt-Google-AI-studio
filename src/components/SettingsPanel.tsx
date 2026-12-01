import { useEffect, useRef, useState } from "react";
import { isInteractiveRuntime, safeInvoke as invoke, safeListen as listen } from "../utils/tauriBridge";
import {
  Settings,
  Mic,
  Minimize2,
  Power,
  Zap,
  Lock,
  CheckCircle2,
  ExternalLink,
  Download,
  RefreshCw,
  RotateCcw,
  AlertTriangle,
  Shield,
  ShieldCheck,
  Keyboard,
} from "lucide-react";
import type {
  AppGlobalSettings,
  HwMicStatus,
  ReleaseEntry,
  StreamerModeStatus,
  UpdateCheckResult,
} from "../types";

const DISCORD_HOTKEY_OPTIONS = [
  "Ctrl+Shift+Alt+F9",
  "Ctrl+Shift+Alt+F10",
  "Ctrl+Shift+Alt+F11",
  "Ctrl+Shift+Alt+F12",
  "Ctrl+Shift+Alt+S",
];

function Toggle({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <button
      type="button"
      onClick={() => onChange(!checked)}
      className={`relative inline-flex h-5 w-10 flex-shrink-0 items-center rounded-full transition-colors ${
        checked ? "bg-[#5b6ef5]" : "bg-[#383d48]"
      }`}
    >
      <span
        className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow transition-transform ${
          checked ? "translate-x-5" : "translate-x-1"
        }`}
      />
    </button>
  );
}

export default function SettingsPanel() {
  const [cfg, setCfg] = useState<AppGlobalSettings | null>(null);
  const [hwMic, setHwMic] = useState<HwMicStatus | null>(null);
  const [savedBanner, setSavedBanner] = useState(false);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [updateResult, setUpdateResult] = useState<UpdateCheckResult | null>(null);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [installingTag, setInstallingTag] = useState<string | null>(null);
  const [confirmRollbackTag, setConfirmRollbackTag] = useState<string | null>(null);
  const [updateStatusMsg, setUpdateStatusMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [resyncingAudio, setResyncingAudio] = useState(false);
  const [resyncMsg, setResyncMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [streamerStatus, setStreamerStatus] = useState<StreamerModeStatus | null>(null);
  const [autoFillCountdown, setAutoFillCountdown] = useState<number | null>(null);
  const [discordHelperMsg, setDiscordHelperMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const savedTimerRef = useRef<number | null>(null);
  const countdownIntervalRef = useRef<number | null>(null);

  const checkForUpdates = async () => {
    setCheckingUpdates(true);
    setUpdateStatusMsg(null);
    try {
      const res = await invoke<UpdateCheckResult>("check_for_updates");
      setUpdateResult(res);
    } catch (e) {
      setUpdateStatusMsg({ ok: false, text: String(e) });
    } finally {
      setCheckingUpdates(false);
    }
  };

  const installVersion = async (release: ReleaseEntry) => {
    setInstallingTag(release.tag_name);
    setConfirmRollbackTag(null);
    setUpdateStatusMsg(null);
    try {
      const msg = await invoke<string>("install_release_version", {
        assetUrl: release.asset_url,
        assetName: release.asset_name,
        tagName: release.tag_name,
      });
      setUpdateStatusMsg({ ok: true, text: msg });
    } catch (e) {
      setUpdateStatusMsg({ ok: false, text: String(e) });
    } finally {
      setInstallingTag(null);
    }
  };

  const handleResyncAudio = async () => {
    if (resyncingAudio) return;
    setResyncingAudio(true);
    setResyncMsg(null);
    try {
      const msg = await invoke<string>("resync_audio_engines");
      setResyncMsg({ ok: true, text: msg });
    } catch (e) {
      setResyncMsg({ ok: false, text: String(e) });
    } finally {
      setResyncingAudio(false);
    }
  };

  const handleSendDiscordKeybind = async (delaySecs: number) => {
    if (autoFillCountdown !== null) return;
    setDiscordHelperMsg(null);
    if (delaySecs > 0) {
      let remaining = delaySecs;
      setAutoFillCountdown(remaining);
      if (countdownIntervalRef.current !== null) clearInterval(countdownIntervalRef.current);
      countdownIntervalRef.current = window.setInterval(() => {
        remaining -= 1;
        if (remaining <= 0) {
          if (countdownIntervalRef.current !== null) {
            clearInterval(countdownIntervalRef.current);
            countdownIntervalRef.current = null;
          }
          setAutoFillCountdown(0);
        } else {
          setAutoFillCountdown(remaining);
        }
      }, 1000);
    } else {
      setAutoFillCountdown(0);
    }
    try {
      const msg = await invoke<string>("send_discord_keybind_after_delay", {
        delaySecs,
      });
      setDiscordHelperMsg({ ok: true, text: msg });
    } catch (e) {
      setDiscordHelperMsg({ ok: false, text: String(e) });
    } finally {
      if (countdownIntervalRef.current !== null) {
        clearInterval(countdownIntervalRef.current);
        countdownIntervalRef.current = null;
      }
      setAutoFillCountdown(null);
    }
  };

  const inDesktopRuntime = isInteractiveRuntime();

  useEffect(() => {
    if (!inDesktopRuntime) return;
    let cancelled = false;
    let hwInFlight = false;
    const loadAll = async () => {
      const [s, m, sm] = await Promise.all([
        invoke<AppGlobalSettings>("get_app_settings"),
        invoke<HwMicStatus>("get_hw_mic_status"),
        invoke<StreamerModeStatus>("get_streamer_mode_status").catch(() => null),
      ]);
      if (!cancelled) {
        setCfg(s);
        setHwMic(m);
        if (sm) setStreamerStatus(sm);
      }
    };
    loadAll().catch(() => {});
    setCheckingUpdates(true);
    invoke<UpdateCheckResult>("check_for_updates")
      .then((res) => {
        if (!cancelled) setUpdateResult(res);
      })
      .catch((e) => {
        if (!cancelled) setUpdateStatusMsg({ ok: false, text: String(e) });
      })
      .finally(() => {
        if (!cancelled) setCheckingUpdates(false);
      });
    const id = setInterval(() => {
      if (hwInFlight || cancelled) return;
      hwInFlight = true;
      Promise.all([
        invoke<HwMicStatus>("get_hw_mic_status"),
        invoke<StreamerModeStatus>("get_streamer_mode_status").catch(() => null),
      ])
        .then(([m, sm]) => {
          if (!cancelled) {
            setHwMic(m);
            if (sm) setStreamerStatus(sm);
          }
        })
        .catch(() => {})
        .finally(() => {
          hwInFlight = false;
        });
    }, 2000);
    const unlistenPromise = listen("app-settings-updated", () => {
      if (!cancelled) loadAll().catch(() => {});
    });
    const unlistenStreamer = listen<StreamerModeStatus>("streamer-mode-changed", (ev) => {
      if (!cancelled) setStreamerStatus(ev.payload);
    });
    return () => {
      cancelled = true;
      clearInterval(id);
      if (savedTimerRef.current !== null) clearTimeout(savedTimerRef.current);
      if (countdownIntervalRef.current !== null) clearInterval(countdownIntervalRef.current);
      unlistenPromise.then((fn) => fn()).catch(() => {});
      unlistenStreamer.then((fn) => fn()).catch(() => {});
    };
  }, [inDesktopRuntime]);

  const pushCfg = async (next: AppGlobalSettings) => {
    const prev = cfg;
    setErrorBanner(null);
    setCfg(next);
    try {
      const saved = await invoke<AppGlobalSettings>("update_app_settings", {
        settings: next,
      });
      setCfg(saved);
      const m = await invoke<HwMicStatus>("get_hw_mic_status");
      setHwMic(m);
      setSavedBanner(true);
      if (savedTimerRef.current !== null) clearTimeout(savedTimerRef.current);
      savedTimerRef.current = window.setTimeout(() => {
        savedTimerRef.current = null;
        setSavedBanner(false);
      }, 1400);
    } catch (e) {
      if (prev) setCfg(prev);
      setErrorBanner(String(e));
    }
  };

  const applyHwVolume = async (pct: number, lock?: boolean) => {
    setErrorBanner(null);
    try {
      const status = await invoke<HwMicStatus>("set_hw_mic_volume", {
        volumePct: pct,
        lockVolume: lock ?? null,
      });
      setHwMic(status);
      setCfg((prev) =>
        prev
          ? {
              ...prev,
              hw_mic_target_pct: status.target_pct,
              lock_hw_mic_volume: status.locked,
            }
          : prev
      );
    } catch (e) {
      setErrorBanner(String(e));
    }
  };

  if (!inDesktopRuntime) {
    return (
      <div className="bg-[#1e222b] border border-white/10 rounded-xl p-6 space-y-2 text-zinc-200 max-w-4xl">
        <div className="flex items-center gap-2 text-sm font-bold">
          <Settings className="w-4 h-4 text-indigo-400" />
          App Settings — Desktop Runtime Required
        </div>
        <p className="text-xs text-zinc-400">
          Launch Streamer Kit on Windows via <span className="font-mono text-zinc-200">npm run tauri dev</span> or the Windows installer to configure System Tray behavior, Startup registry integration, and the 80% hardware mic lock.
        </p>
      </div>
    );
  }

  if (!cfg) {
    return <div className="text-zinc-400 text-sm p-6">Loading App Settings...</div>;
  }

  return (
    <div className="max-w-4xl space-y-5 text-zinc-100 select-none pb-8">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-lg font-extrabold tracking-tight flex items-center gap-2">
            <Settings className="w-5 h-5 text-indigo-400" />
            App Settings &amp; System Behavior
          </h1>
          <p className="text-xs text-zinc-400 mt-0.5">
            Configure System Tray behavior, Taskbar hiding, 80% Hardware PnP Mic protection, and Low-Latency WASAPI buffers.
          </p>
        </div>

        <div className="flex items-center gap-2.5">
          {errorBanner && (
            <span className="text-xs font-semibold text-rose-400 max-w-xs truncate" title={errorBanner}>
              {errorBanner}
            </span>
          )}
          {savedBanner && (
            <span className="flex items-center gap-1 text-xs font-semibold text-emerald-400">
              <CheckCircle2 className="w-3.5 h-3.5" /> Saved
            </span>
          )}
          <button
            onClick={() => invoke("hide_main_to_tray").catch(() => {})}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#252a34] hover:bg-[#303643] border border-white/10 text-xs font-semibold text-zinc-200"
          >
            <Minimize2 className="w-3.5 h-3.5 text-indigo-400" />
            Send to System Tray Now
          </button>
        </div>
      </div>

      {/* SECTION 1: STREAMER MODE & DISCORD AUTO-SYNC */}
      <div className="bg-[#1e222b] border border-indigo-500/30 rounded-xl p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2 text-xs font-bold uppercase tracking-wider text-indigo-300">
            {streamerStatus?.active ? (
              <ShieldCheck className="w-4 h-4 text-cyan-300" />
            ) : (
              <Shield className="w-4 h-4" />
            )}
            Streamer Mode &amp; Discord Auto-Sync (Alt+S)
          </div>
          <div className="flex items-center gap-2">
            <span
              className={`px-2 py-0.5 rounded text-[11px] font-semibold border ${
                streamerStatus?.discord_running
                  ? "bg-emerald-500/15 border-emerald-400/35 text-emerald-300"
                  : "bg-zinc-800 border-white/10 text-zinc-400"
              }`}
            >
              {streamerStatus?.discord_running ? "Discord Running" : "Discord Not Detected"}
            </span>
            {streamerStatus?.broadcast_app_running && (
              <span className="px-2 py-0.5 rounded text-[11px] font-semibold bg-cyan-500/15 border border-cyan-400/35 text-cyan-300">
                OBS / Meld Active
              </span>
            )}
          </div>
        </div>

        <div className="divide-y divide-white/5 space-y-3">
          <div className="flex items-center justify-between gap-3 pt-1">
            <div>
              <div className="text-sm font-semibold text-zinc-100">
                Automatically enable/disable Discord Streamer Mode
              </div>
              <div className="text-xs text-zinc-400">
                When you click <strong>Streamer Mode</strong> in the top bar (or press{" "}
                <span className="font-mono text-zinc-300">Alt+S</span>), Streamer Kit triggers Discord&apos;s
                built-in Streamer Mode automatically via your linked Discord keybind—even if you stream with Meld Studio.
              </div>
            </div>
            <Toggle
              checked={cfg.streamer_mode_discord_sync ?? true}
              onChange={(v) => pushCfg({ ...cfg, streamer_mode_discord_sync: v })}
            />
          </div>

          <div className="pt-3 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex items-center gap-2">
                <Keyboard className="w-4 h-4 text-indigo-400 flex-shrink-0" />
                <div>
                  <div className="text-xs font-semibold text-zinc-200">
                    Linked Discord Keybind
                  </div>
                  <div className="text-[11px] text-zinc-500">
                    Matches the shortcut bound to &ldquo;Toggle Streamer Mode&rdquo; inside Discord Settings → Keybinds.
                  </div>
                </div>
              </div>
              <select
                value={cfg.streamer_mode_discord_hotkey || "Ctrl+Shift+Alt+F9"}
                onChange={(e) =>
                  pushCfg({ ...cfg, streamer_mode_discord_hotkey: e.target.value })
                }
                className="bg-[#151820] border border-white/15 rounded-lg px-2.5 py-1.5 text-xs font-mono font-semibold text-zinc-100 focus:outline-none focus:border-indigo-400"
              >
                {DISCORD_HOTKEY_OPTIONS.map((opt) => (
                  <option key={opt} value={opt}>
                    {opt}
                  </option>
                ))}
              </select>
            </div>

            <div className="bg-[#151820] border border-white/10 rounded-lg p-3.5 space-y-2.5">
              <div className="text-[11px] text-zinc-300 leading-relaxed">
                <strong className="text-indigo-300">One-Time 10-Second Discord Link:</strong> Open{" "}
                <span className="font-semibold text-zinc-100">
                  Discord → User Settings → Keybinds → Add a Keybind
                </span>
                , set Action to{" "}
                <span className="font-semibold text-emerald-300">Toggle Streamer Mode</span>, click{" "}
                <span className="font-semibold text-zinc-100">Record Keybind</span>, then click{" "}
                <strong>Auto-Fill into Discord (3s)</strong> below (or press{" "}
                <span className="font-mono text-zinc-200">
                  {cfg.streamer_mode_discord_hotkey || "Ctrl+Shift+Alt+F9"}
                </span>{" "}
                manually).
              </div>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    disabled={autoFillCountdown !== null}
                    onClick={() => handleSendDiscordKeybind(3)}
                    className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-xs font-bold text-white shadow disabled:opacity-60"
                  >
                    <Keyboard className="w-3.5 h-3.5" />
                    {autoFillCountdown !== null
                      ? autoFillCountdown > 0
                        ? `Click Discord Box Now (${autoFillCountdown}s)...`
                        : "Sending Keybind..."
                      : "Auto-Fill into Discord (3s)"}
                  </button>
                  <button
                    type="button"
                    disabled={autoFillCountdown !== null}
                    onClick={() => handleSendDiscordKeybind(0)}
                    className="px-3 py-1.5 rounded-lg bg-[#252a34] hover:bg-[#303643] border border-white/10 text-xs font-semibold text-zinc-200 disabled:opacity-50"
                  >
                    Test / Resync Discord Now
                  </button>
                </div>
                {discordHelperMsg && (
                  <span
                    className={`text-xs font-medium ${
                      discordHelperMsg.ok ? "text-emerald-300" : "text-rose-300"
                    }`}
                  >
                    {discordHelperMsg.text}
                  </span>
                )}
              </div>
            </div>
          </div>

          <div className="flex items-center justify-between gap-3 pt-3">
            <div>
              <div className="text-sm font-semibold text-zinc-100">
                Auto-enable Streamer Mode when Meld Studio or OBS opens
              </div>
              <div className="text-xs text-zinc-400">
                Automatically turns Streamer Mode (and Discord Streamer Mode) ON when Meld Studio or OBS starts, and turns it back OFF when you close them.
              </div>
            </div>
            <Toggle
              checked={cfg.streamer_mode_auto_detect_obs_meld ?? false}
              onChange={(v) => pushCfg({ ...cfg, streamer_mode_auto_detect_obs_meld: v })}
            />
          </div>

          <div className="flex items-center justify-between gap-3 pt-3">
            <div>
              <div className="text-sm font-semibold text-zinc-100">
                Ensure AI Mic Filter is active when entering Streamer Mode
              </div>
              <div className="text-xs text-zinc-400">
                Automatically starts your AI Mic Filter and enforces Ghost HUD capture-hiding whenever Streamer Mode is turned ON.
              </div>
            </div>
            <Toggle
              checked={cfg.streamer_mode_ensure_mic ?? true}
              onChange={(v) => pushCfg({ ...cfg, streamer_mode_ensure_mic: v })}
            />
          </div>
        </div>
      </div>

      {/* SECTION 2: SYSTEM TRAY & TASKBAR */}
      <div className="bg-[#1e222b] border border-white/10 rounded-xl p-5 space-y-4">
        <div className="flex items-center gap-2 text-xs font-bold uppercase tracking-wider text-indigo-300">
          <Minimize2 className="w-4 h-4" />
          System Tray &amp; Taskbar Behavior
        </div>

        <div className="divide-y divide-white/5 space-y-3">
          <div className="flex items-center justify-between pt-1">
            <div>
              <div className="text-sm font-semibold text-zinc-100">
                Close button (✕) sends app to System Tray
              </div>
              <div className="text-xs text-zinc-400">
                Clicking ✕ hides Streamer Kit to the bottom-right Windows System Tray instead of quitting, keeping your AI Mic &amp; Overlays active. (Use Right-Click Tray → Quit Completely to exit.)
              </div>
            </div>
            <Toggle
              checked={cfg.close_to_tray}
              onChange={(v) => pushCfg({ ...cfg, close_to_tray: v })}
            />
          </div>

          <div className="flex items-center justify-between pt-3">
            <div>
              <div className="text-sm font-semibold text-zinc-100">
                Minimize button (—) hides to System Tray instead of Taskbar
              </div>
              <div className="text-xs text-zinc-400">
                Minimizing removes Streamer Kit from your Windows Taskbar and tucks it cleanly into the System Tray. Left-click the tray icon anytime to pop it back up.
              </div>
            </div>
            <Toggle
              checked={cfg.minimize_to_tray}
              onChange={(v) => pushCfg({ ...cfg, minimize_to_tray: v })}
            />
          </div>

          <div className="flex items-center justify-between pt-3">
            <div>
              <div className="text-sm font-semibold text-zinc-100">
                Always hide from Taskbar (Pure Tray Utility Mode)
              </div>
              <div className="text-xs text-zinc-400">
                Keeps Streamer Kit off the Taskbar even while this window is open on screen.
              </div>
            </div>
            <Toggle
              checked={cfg.always_hide_from_taskbar}
              onChange={(v) => pushCfg({ ...cfg, always_hide_from_taskbar: v })}
            />
          </div>

          <div className="flex items-center justify-between pt-3">
            <div>
              <div className="text-sm font-semibold text-zinc-100">
                Start minimized in System Tray when opened
              </div>
              <div className="text-xs text-zinc-400">
                Launches silently into the System Tray with zero window popup.
              </div>
            </div>
            <Toggle
              checked={cfg.start_minimized_to_tray}
              onChange={(v) => pushCfg({ ...cfg, start_minimized_to_tray: v })}
            />
          </div>

          <div className="flex items-center justify-between pt-3">
            <div className="flex items-start gap-2">
              <Power className="w-4 h-4 text-emerald-400 mt-0.5 flex-shrink-0" />
              <div>
                <div className="text-sm font-semibold text-zinc-100">
                  Launch Streamer Kit automatically when Windows starts
                </div>
                <div className="text-xs text-zinc-400">
                  Registers StreamerKit.exe in Windows CurrentVersion\Run (combine with &ldquo;Auto-start Mic&rdquo; + &ldquo;Start minimized in Tray&rdquo; for hands-free boot!).
                </div>
              </div>
            </div>
            <Toggle
              checked={cfg.launch_at_startup}
              onChange={(v) => pushCfg({ ...cfg, launch_at_startup: v })}
            />
          </div>
        </div>
      </div>

      {/* SECTION 2: PHYSICAL PNP MIC 80% HARDWARE GAIN GUARD */}
      <div className="bg-[#1e222b] border border-indigo-500/25 rounded-xl p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2 text-xs font-bold uppercase tracking-wider text-cyan-300">
            <Mic className="w-4 h-4" />
            Physical Microphone Windows System Volume Guard (80% Sweet Spot)
          </div>
          <button
            onClick={() => applyHwVolume(80, true)}
            className="flex items-center gap-1.5 px-3 py-1 rounded-md bg-emerald-600 hover:bg-emerald-500 text-xs font-bold text-white shadow"
          >
            <Lock className="w-3 h-3" />
            Set &amp; Lock to 80% Now
          </button>
        </div>

        <p className="text-xs text-zinc-400">
          Directly controls your physical USB PnP microphone&apos;s Windows Sound Control Panel level (never touches{" "}
          <span className="font-mono text-zinc-300">CABLE Output</span>). Keeping your PnP mic at{" "}
          <span className="text-emerald-300 font-semibold">80%</span> prevents analog preamp clipping and harsh distortion before audio reaches the AI denoiser.
        </p>

        <div className="bg-[#151820] border border-white/10 rounded-lg p-3.5 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <div className="flex items-center gap-2">
              <span className="text-zinc-400">Detected Physical Mic:</span>
              <span className="font-semibold text-zinc-100">
                {hwMic?.device_name ?? "Detecting..."}
              </span>
              {hwMic?.is_windows_default && (
                <span className="px-1.5 py-0.5 rounded bg-emerald-500/15 border border-emerald-500/30 text-[10px] font-semibold text-emerald-300">
                  Windows Default Mic
                </span>
              )}
            </div>
            <div className="font-mono text-xs">
              Live Windows Level:{" "}
              <span
                className={`font-bold ${
                  hwMic?.volume_pct === 80 ? "text-emerald-400" : "text-amber-300"
                }`}
              >
                {hwMic?.volume_pct ?? cfg.hw_mic_target_pct}%
              </span>
            </div>
          </div>

          <div className="flex items-center gap-3">
            <span className="text-xs text-zinc-400 w-24">Target Level</span>
            <input
              type="range"
              min={10}
              max={100}
              step={1}
              value={cfg.hw_mic_target_pct}
              onChange={(e) => applyHwVolume(parseInt(e.target.value, 10))}
              className="flex-1 accent-[#5b6ef5]"
            />
            <span className="text-xs font-mono font-bold text-zinc-100 w-12 text-right">
              {cfg.hw_mic_target_pct}%
            </span>
          </div>

          <div className="flex items-center justify-between pt-2 border-t border-white/5">
            <div>
              <div className="text-xs font-semibold text-zinc-200">
                Auto-Lock Physical Mic Volume (blocks Discord / Games / Browser from boosting to 100%)
              </div>
              <div className="text-[11px] text-zinc-500">
                Checks every 2 seconds and gently restores {cfg.hw_mic_target_pct}% if another app alters your Windows mic slider.
              </div>
            </div>
            <Toggle
              checked={cfg.lock_hw_mic_volume}
              onChange={(v) => pushCfg({ ...cfg, lock_hw_mic_volume: v })}
            />
          </div>
        </div>
      </div>

      {/* SECTION 3: ULTRA-LOW LATENCY & SLEEP/WAKE AUTO-RECOVERY */}
      <div className="bg-[#1e222b] border border-white/10 rounded-xl p-5 space-y-4">
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-start gap-2.5">
            <Zap className="w-4 h-4 text-amber-400 mt-0.5 flex-shrink-0" />
            <div>
              <div className="text-sm font-semibold text-zinc-100">
                Ultra-Low Latency WASAPI Buffer &amp; Anti-Drift Engine
              </div>
              <div className="text-xs text-zinc-400 mt-0.5">
                Locks the output ring to ~14 ms with Silence-Snap zero-artifact drift resetting and proportional resampling so voice delay stays green and never creeps up over long streams.
              </div>
            </div>
          </div>
          <Toggle
            checked={cfg.ultra_low_latency}
            onChange={(v) => pushCfg({ ...cfg, ultra_low_latency: v })}
          />
        </div>

        <div className="pt-3 border-t border-white/5 flex items-center justify-between gap-3">
          <div className="flex items-start gap-2.5">
            <RefreshCw className="w-4 h-4 text-cyan-400 mt-0.5 flex-shrink-0" />
            <div>
              <div className="text-sm font-semibold text-zinc-100">
                Sleep/Wake &amp; USB Hot-Plug Audio Auto-Recovery
              </div>
              <div className="text-xs text-zinc-400 mt-0.5">
                Automatically detects Windows Sleep/Wake, USB microphone unplug/replug, or stalled WASAPI virtual cables and reconnects your exact devices without restarting the app.
              </div>
            </div>
          </div>
          <Toggle
            checked={cfg.auto_recover_audio ?? true}
            onChange={(v) => pushCfg({ ...cfg, auto_recover_audio: v })}
          />
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-white/5">
          <div className="text-xs">
            {resyncMsg ? (
              <span className={resyncMsg.ok ? "text-emerald-300" : "text-rose-300"}>
                {resyncMsg.text}
              </span>
            ) : (
              <span className="text-zinc-500">
                Experiencing a glitch after switching headsets or waking Windows?
              </span>
            )}
          </div>
          <button
            type="button"
            disabled={resyncingAudio}
            onClick={handleResyncAudio}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#252a34] hover:bg-[#303643] border border-white/10 text-xs font-semibold text-zinc-200 disabled:opacity-50"
          >
            <RefreshCw className={`w-3.5 h-3.5 text-cyan-400 ${resyncingAudio ? "animate-spin" : ""}`} />
            {resyncingAudio ? "Resyncing Audio..." : "Resync Audio Engines Now"}
          </button>
        </div>

        <div className="bg-[#151820] border border-white/5 rounded-lg px-3.5 py-2.5 text-[11px] text-zinc-400 flex items-center justify-between gap-3">
          <span>
            <strong className="text-zinc-200">Pro Tip for VB-CABLE:</strong> Open{" "}
            <span className="font-mono text-zinc-300">C:\Program Files\VB\CABLE\VBCABLE_ControlPanel.exe</span>{" "}
            as Administrator → Options → Max Latency → <strong className="text-emerald-300">1024 smp</strong> to remove VB-CABLE&apos;s factory 149 ms buffer.
          </span>
          <ExternalLink className="w-3.5 h-3.5 text-zinc-500 flex-shrink-0" />
        </div>
      </div>

      {/* SECTION 4: AUTO-UPDATES & VERSION ROLLBACK */}
      <div className="bg-[#1e222b] border border-white/10 rounded-xl p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-start gap-2.5">
            <Download className="w-4 h-4 text-emerald-400 mt-0.5 flex-shrink-0" />
            <div>
              <div className="text-sm font-semibold text-zinc-100">
                App Updates &amp; Version Rollback
              </div>
              <div className="text-xs text-zinc-400 mt-0.5">
                Installed:{" "}
                <span className="font-mono text-zinc-200">
                  {updateResult?.current.current_build_tag ?? "v0.1.0"}
                </span>{" "}
                — update in one click or roll back to any older release if a new build has bugs.
              </div>
            </div>
          </div>

          <button
            type="button"
            disabled={checkingUpdates || installingTag !== null}
            onClick={() => checkForUpdates()}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#252a34] hover:bg-[#303643] border border-white/10 text-xs font-semibold text-zinc-200 disabled:opacity-50"
          >
            <RefreshCw className={`w-3.5 h-3.5 text-indigo-400 ${checkingUpdates ? "animate-spin" : ""}`} />
            {checkingUpdates ? "Checking..." : "Check for Updates"}
          </button>
        </div>

        {updateStatusMsg && (
          <div
            className={`px-3.5 py-2.5 rounded-lg border text-xs flex items-center gap-2 ${
              updateStatusMsg.ok
                ? "bg-emerald-500/10 border-emerald-500/30 text-emerald-200"
                : "bg-rose-500/10 border-rose-500/30 text-rose-200"
            }`}
          >
            {updateStatusMsg.ok ? (
              <CheckCircle2 className="w-4 h-4 flex-shrink-0" />
            ) : (
              <AlertTriangle className="w-4 h-4 flex-shrink-0" />
            )}
            <span>{updateStatusMsg.text}</span>
          </div>
        )}

        {updateResult && updateResult.update_available && updateResult.latest && (
          <div className="bg-emerald-500/10 border border-emerald-500/35 rounded-lg p-3.5 flex flex-wrap items-center justify-between gap-3">
            <div className="space-y-0.5">
              <div className="text-xs font-bold text-emerald-300">
                New Update Available: {updateResult.latest.name}
              </div>
              <div className="text-[11px] text-zinc-300">
                Tag <span className="font-mono">{updateResult.latest.tag_name}</span> •{" "}
                {(updateResult.latest.asset_size_bytes / (1024 * 1024)).toFixed(1)} MB
              </div>
            </div>
            <button
              type="button"
              disabled={installingTag !== null}
              onClick={() => installVersion(updateResult.latest!)}
              className="flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-xs font-bold text-white shadow disabled:opacity-50"
            >
              <Download className="w-3.5 h-3.5" />
              {installingTag === updateResult.latest.tag_name ? "Downloading & Installing..." : "Update Now"}
            </button>
          </div>
        )}

        {updateResult && !updateResult.update_available && (
          <div className="bg-[#151820] border border-white/5 rounded-lg px-3.5 py-2 text-xs text-emerald-300 flex items-center gap-2">
            <CheckCircle2 className="w-3.5 h-3.5" />
            You are running the latest available release.
          </div>
        )}

        {updateResult && updateResult.releases.length > 0 && (
          <div className="space-y-2">
            <div className="flex items-center gap-1.5 text-[11px] font-bold uppercase tracking-wider text-zinc-400">
              <RotateCcw className="w-3.5 h-3.5" />
              Available Versions &amp; Rollback History
            </div>
            <div className="bg-[#151820] border border-white/10 rounded-lg divide-y divide-white/5 max-h-60 overflow-y-auto">
              {updateResult.releases.map((rel) => {
                const isBusy = installingTag === rel.tag_name;
                const isConfirming = confirmRollbackTag === rel.tag_name;
                const dateLabel = rel.published_at
                  ? new Date(rel.published_at).toLocaleDateString(undefined, {
                      month: "short",
                      day: "numeric",
                      year: "numeric",
                    })
                  : "";
                return (
                  <div
                    key={rel.tag_name}
                    className="px-3.5 py-2.5 flex flex-wrap items-center justify-between gap-2 text-xs"
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        <span className="font-semibold text-zinc-100 truncate">{rel.name}</span>
                        {rel.is_current && (
                          <span className="px-1.5 py-0.5 rounded bg-indigo-500/20 border border-indigo-400/35 text-[10px] font-bold text-indigo-200">
                            Installed
                          </span>
                        )}
                        {rel.is_newer && (
                          <span className="px-1.5 py-0.5 rounded bg-emerald-500/20 border border-emerald-400/35 text-[10px] font-bold text-emerald-200">
                            Newer
                          </span>
                        )}
                      </div>
                      <div className="text-[11px] text-zinc-500 font-mono">
                        {rel.tag_name} • {(rel.asset_size_bytes / (1024 * 1024)).toFixed(1)} MB
                        {dateLabel ? ` • ${dateLabel}` : ""}
                      </div>
                    </div>

                    <div className="flex items-center gap-1.5">
                      {rel.is_current ? (
                        <button
                          type="button"
                          disabled={installingTag !== null}
                          onClick={() => installVersion(rel)}
                          className="px-2.5 py-1 rounded-md bg-white/5 hover:bg-white/10 border border-white/10 text-[11px] font-semibold text-zinc-300 disabled:opacity-50"
                        >
                          {isBusy ? "Installing..." : "Reinstall"}
                        </button>
                      ) : rel.is_newer ? (
                        <button
                          type="button"
                          disabled={installingTag !== null}
                          onClick={() => installVersion(rel)}
                          className="px-2.5 py-1 rounded-md bg-emerald-600/80 hover:bg-emerald-500 text-[11px] font-bold text-white disabled:opacity-50"
                        >
                          {isBusy ? "Downloading..." : "Install Update"}
                        </button>
                      ) : isConfirming ? (
                        <>
                          <button
                            type="button"
                            disabled={installingTag !== null}
                            onClick={() => installVersion(rel)}
                            className="px-2.5 py-1 rounded-md bg-amber-600 hover:bg-amber-500 text-[11px] font-bold text-white disabled:opacity-50"
                          >
                            {isBusy ? "Rolling Back..." : "Confirm Rollback"}
                          </button>
                          <button
                            type="button"
                            onClick={() => setConfirmRollbackTag(null)}
                            className="px-2 py-1 rounded-md bg-white/5 hover:bg-white/10 text-[11px] text-zinc-400"
                          >
                            Cancel
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          disabled={installingTag !== null}
                          onClick={() => setConfirmRollbackTag(rel.tag_name)}
                          className="flex items-center gap-1 px-2.5 py-1 rounded-md bg-amber-500/15 hover:bg-amber-500/25 border border-amber-400/35 text-[11px] font-semibold text-amber-200 disabled:opacity-50"
                        >
                          <RotateCcw className="w-3 h-3" />
                          Roll Back
                        </button>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
