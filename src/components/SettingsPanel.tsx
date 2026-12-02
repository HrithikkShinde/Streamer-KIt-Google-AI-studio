import { useEffect, useRef, useState, type MouseEvent } from "react";
import { isInteractiveRuntime, isTauriRuntime, safeInvoke as invoke, safeListen as listen } from "../utils/tauriBridge";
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
  ChevronDown,
  ChevronRight,
  HardDrive,
  Upload,
  FolderSync,
  Save,
} from "lucide-react";
import type {
  AppGlobalSettings,
  HwMicStatus,
  ReleaseEntry,
  StreamerModeStatus,
  UpdateCheckResult,
} from "../types";

const MAX_ROLLBACK_VERSIONS = 2;
const DEFAULT_REPO_SLUG = "HrithikkShinde/streamer-kit-plus";

let settingsCache: AppGlobalSettings | null = null;
let hwMicCache: HwMicStatus | null = null;

function formatVersionLabel(tag: string, rawName?: string, buildNumber?: number | null): string {
  const trimmedTag = tag.trim();
  const semver = trimmedTag.match(/^v?(\d+\.\d+(?:\.\d+)?)/i);
  const buildFromTag = trimmedTag.match(/build[.-](\d+)/i);
  const resolvedBuild = buildNumber ?? (buildFromTag ? Number(buildFromTag[1]) : null);
  if (semver) {
    return resolvedBuild !== null
      ? `v${semver[1]} (Build ${resolvedBuild})`
      : `v${semver[1]}`;
  }
  const cleaned = (rawName ?? "").trim();
  if (cleaned && !cleaned.endsWith("(Build") && !cleaned.endsWith("(")) {
    return cleaned;
  }
  return trimmedTag || "v0.1.0";
}

function formatReleaseDate(iso: string): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
  });
}

function formatReleaseSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "";
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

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
  const [cfg, setCfg] = useState<AppGlobalSettings | null>(settingsCache);
  const [hwMic, setHwMic] = useState<HwMicStatus | null>(hwMicCache);
  const [savedBanner, setSavedBanner] = useState(false);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [updateResult, setUpdateResult] = useState<UpdateCheckResult | null>(null);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [installingTag, setInstallingTag] = useState<string | null>(null);
  const [confirmRollbackTag, setConfirmRollbackTag] = useState<string | null>(null);
  const [showRollbackHistory, setShowRollbackHistory] = useState(false);
  const [showReleaseNotes, setShowReleaseNotes] = useState(false);
  const [updateStatusMsg, setUpdateStatusMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [resyncingAudio, setResyncingAudio] = useState(false);
  const [resyncMsg, setResyncMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [streamerStatus, setStreamerStatus] = useState<StreamerModeStatus | null>(null);
  const [autoFillCountdown, setAutoFillCountdown] = useState<number | null>(null);
  const [discordHelperMsg, setDiscordHelperMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [backupFolderInput, setBackupFolderInput] = useState(
    () => settingsCache?.auto_backup_folder || ""
  );
  const [backupBusy, setBackupBusy] = useState(false);
  const [backupMsg, setBackupMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const restoreInputRef = useRef<HTMLInputElement | null>(null);
  const savedTimerRef = useRef<number | null>(null);
  const countdownIntervalRef = useRef<number | null>(null);
  const hwVolTimerRef = useRef<number | null>(null);
  const pendingHwVolRef = useRef<number | null>(null);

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
        expectedSha256: release.asset_sha256 ?? null,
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
    const loadFast = async () => {
      const [s, sm] = await Promise.all([
        invoke<AppGlobalSettings>("get_app_settings"),
        invoke<StreamerModeStatus>("get_streamer_mode_status").catch(() => null),
      ]);
      if (!cancelled) {
        settingsCache = s;
        setCfg(s);
        setBackupFolderInput(s.auto_backup_folder || "");
        if (sm) setStreamerStatus(sm);
      }
    };
    const loadHw = () => {
      invoke<HwMicStatus>("get_hw_mic_status")
        .then((m) => {
          if (!cancelled) {
            hwMicCache = m;
            setHwMic(m);
          }
        })
        .catch(() => {});
    };
    loadFast().catch((e) => {
      if (!cancelled) setErrorBanner(`Failed to load settings: ${String(e)}`);
    });
    loadHw();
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
            hwMicCache = m;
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
      if (!cancelled) {
        loadFast().catch(() => {});
        loadHw();
      }
    });
    const unlistenStreamer = listen<StreamerModeStatus>("streamer-mode-changed", (ev) => {
      if (!cancelled) setStreamerStatus(ev.payload);
    });
    return () => {
      cancelled = true;
      clearInterval(id);
      if (savedTimerRef.current !== null) clearTimeout(savedTimerRef.current);
      if (countdownIntervalRef.current !== null) clearInterval(countdownIntervalRef.current);
      if (hwVolTimerRef.current !== null) clearTimeout(hwVolTimerRef.current);
      unlistenPromise.then((fn) => fn()).catch(() => {});
      unlistenStreamer.then((fn) => fn()).catch(() => {});
    };
  }, [inDesktopRuntime]);

  const pushCfg = async (next: AppGlobalSettings) => {
    const prev = cfg;
    setErrorBanner(null);
    settingsCache = next;
    setCfg(next);
    try {
      const saved = await invoke<AppGlobalSettings>("update_app_settings", {
        settings: next,
      });
      settingsCache = saved;
      setCfg(saved);
      invoke<HwMicStatus>("get_hw_mic_status")
        .then((m) => {
          hwMicCache = m;
          setHwMic(m);
        })
        .catch(() => {});
      setSavedBanner(true);
      if (savedTimerRef.current !== null) clearTimeout(savedTimerRef.current);
      savedTimerRef.current = window.setTimeout(() => {
        savedTimerRef.current = null;
        setSavedBanner(false);
      }, 1400);
    } catch (e) {
      if (prev) {
        settingsCache = prev;
        setCfg(prev);
      }
      setErrorBanner(String(e));
    }
  };

  const handleDownloadBackup = async () => {
    if (backupBusy) return;
    setBackupBusy(true);
    setBackupMsg(null);
    try {
      const jsonText = await invoke<string>("export_full_backup");
      const dateStamp = new Date().toISOString().slice(0, 10);
      const blob = new Blob([jsonText], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      try {
        const a = document.createElement("a");
        a.href = url;
        a.download = `streamer-kit-backup-${dateStamp}.json`;
        document.body.appendChild(a);
        a.click();
        document.body.removeChild(a);
      } finally {
        window.setTimeout(() => URL.revokeObjectURL(url), 1000);
      }
      setBackupMsg({
        ok: true,
        text: `Exported streamer-kit-backup-${dateStamp}.json (move into Google Drive / OneDrive to keep it safe across PC formats).`,
      });
    } catch (e) {
      setBackupMsg({ ok: false, text: `Export failed: ${String(e)}` });
    } finally {
      setBackupBusy(false);
    }
  };

  const MAX_BACKUP_FILE_BYTES = 8 * 1024 * 1024;

  const handleRestoreBackupFile = async (file: File | null) => {
    if (!file || backupBusy) return;
    if (file.size > MAX_BACKUP_FILE_BYTES) {
      setBackupMsg({ ok: false, text: "Restore failed: Backup file exceeds the 8 MB safety limit." });
      if (restoreInputRef.current) restoreInputRef.current.value = "";
      return;
    }
    setBackupBusy(true);
    setBackupMsg(null);
    try {
      const text = await file.text();
      const msg = await invoke<string>("import_full_backup", { backupJson: text });
      const fresh = await invoke<AppGlobalSettings>("get_app_settings");
      settingsCache = fresh;
      setCfg(fresh);
      setBackupFolderInput(fresh.auto_backup_folder || "");
      setBackupMsg({ ok: true, text: msg });
    } catch (e) {
      setBackupMsg({ ok: false, text: `Restore failed: ${String(e)}` });
    } finally {
      setBackupBusy(false);
      if (restoreInputRef.current) restoreInputRef.current.value = "";
    }
  };

  const handleSaveBackupFolder = async (alsoWriteNow: boolean) => {
    if (backupBusy) return;
    setBackupBusy(true);
    setBackupMsg(null);
    try {
      const cleaned = backupFolderInput.trim();
      const currentSettings = cfg ?? (await invoke<AppGlobalSettings>("get_app_settings"));
      const saved = await invoke<AppGlobalSettings>("update_app_settings", {
        settings: {
          ...currentSettings,
          auto_backup_folder: cleaned,
        },
      });
      settingsCache = saved;
      setCfg(saved);
      setBackupFolderInput(saved.auto_backup_folder || "");
      if (alsoWriteNow) {
        const writtenPath = await invoke<string>("save_backup_to_folder", {
          folderPath: cleaned,
        });
        setBackupMsg({ ok: true, text: `Saved backup to ${writtenPath}` });
      } else {
        setBackupMsg({
          ok: true,
          text: cleaned
            ? `Auto-backup folder saved (${cleaned}).`
            : "Auto-backup folder cleared.",
        });
      }
    } catch (e) {
      setBackupMsg({ ok: false, text: String(e) });
    } finally {
      setBackupBusy(false);
    }
  };

  const applyHwVolume = async (pct: number, lock?: boolean) => {
    setErrorBanner(null);
    pendingHwVolRef.current = null;
    if (hwVolTimerRef.current !== null) {
      clearTimeout(hwVolTimerRef.current);
      hwVolTimerRef.current = null;
    }
    try {
      const status = await invoke<HwMicStatus>("set_hw_mic_volume", {
        volumePct: pct,
        lockVolume: lock ?? null,
      });
      hwMicCache = status;
      setHwMic(status);
      setCfg((prev) => {
        if (!prev) return prev;
        const next = {
          ...prev,
          hw_mic_target_pct: status.target_pct,
          lock_hw_mic_volume: status.locked,
        };
        settingsCache = next;
        return next;
      });
    } catch (e) {
      setErrorBanner(String(e));
    }
  };

  const scheduleHwVolume = (pct: number) => {
    setCfg((prev) => (prev ? { ...prev, hw_mic_target_pct: pct } : prev));
    pendingHwVolRef.current = pct;
    if (hwVolTimerRef.current !== null) {
      clearTimeout(hwVolTimerRef.current);
    }
    hwVolTimerRef.current = window.setTimeout(() => {
      hwVolTimerRef.current = null;
      const target = pendingHwVolRef.current;
      if (target !== null) {
        void applyHwVolume(target);
      }
    }, 150);
  };

  const flushHwVolume = () => {
    if (pendingHwVolRef.current !== null) {
      void applyHwVolume(pendingHwVolRef.current);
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
              onChange={(e) => scheduleHwVolume(parseInt(e.target.value, 10))}
              onPointerUp={flushHwVolume}
              onKeyUp={flushHwVolume}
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
                Automatically adapts the output cushion to your mic&apos;s WASAPI burst interval with Silence-Snap &amp; Silence-Refill so voice delay stays tight without underruns. Turn off for extra jitter headroom on high-load games.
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
                USB Unplug Hardware Auto-Reconnect (Optional)
              </div>
              <div className="text-xs text-zinc-400 mt-0.5">
                Only reconnects if Windows reports your physical USB mic was unplugged. Never shuts down a live mic on wake or CPU spikes—live buffer flushing keeps delay locked automatically even with this OFF.
              </div>
            </div>
          </div>
          <Toggle
            checked={cfg.auto_recover_audio ?? false}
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

      {/* SECTION 3.5: FULL BACKUP & GOOGLE DRIVE / ONEDRIVE FOLDER SYNC */}
      <div className="bg-[#1e222b] border border-emerald-500/25 rounded-xl p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2 text-xs font-bold uppercase tracking-wider text-emerald-300">
            <HardDrive className="w-4 h-4" />
            Backup &amp; Google Drive / OneDrive Folder Sync (.json)
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={backupBusy}
              onClick={handleDownloadBackup}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-xs font-bold text-white shadow disabled:opacity-50"
            >
              <Download className="w-3.5 h-3.5" />
              Export Full Backup (.json)
            </button>
            <button
              type="button"
              disabled={backupBusy}
              onClick={() => restoreInputRef.current?.click()}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#252a34] hover:bg-[#303643] border border-white/10 text-xs font-semibold text-zinc-200 disabled:opacity-50"
            >
              <Upload className="w-3.5 h-3.5 text-indigo-400" />
              Restore from .json
            </button>
            <input
              ref={restoreInputRef}
              type="file"
              accept=".json,application/json"
              className="hidden"
              onChange={(e) => void handleRestoreBackupFile(e.target.files?.[0] ?? null)}
            />
          </div>
        </div>

        <p className="text-xs text-zinc-400 leading-relaxed">
          Exports all of your Streamer Kit settings, AI Mic presets, Audio Router strips, Stream Chat config, and Now Playing
          overlay preferences into a single portable{" "}
          <span className="font-mono text-zinc-200">streamer-kit-backup.json</span> file on your PC. Point the folder below to
          your synced <strong className="text-zinc-200">Google Drive for Desktop</strong> or{" "}
          <strong className="text-zinc-200">OneDrive</strong> folder so a clean Windows format never wipes your setup.
        </p>

        <div className="bg-[#151820] border border-white/10 rounded-lg p-3.5 space-y-3">
          <div className="flex items-center gap-2 text-xs font-semibold text-zinc-200">
            <FolderSync className="w-4 h-4 text-emerald-400 flex-shrink-0" />
            Google Drive / OneDrive Auto-Backup Folder Path
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="text"
              value={backupFolderInput}
              onChange={(e) => setBackupFolderInput(e.target.value)}
              placeholder="e.g. G:\My Drive\StreamerKit  or  C:\Users\You\OneDrive\StreamerKit"
              className="flex-1 min-w-[260px] bg-[#1e222b] border border-white/10 rounded-lg px-3 py-1.5 text-xs font-mono text-zinc-100 placeholder:text-zinc-500 focus:outline-none focus:border-emerald-400"
            />
            <button
              type="button"
              disabled={backupBusy}
              onClick={() => void handleSaveBackupFolder(false)}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#252a34] hover:bg-[#303643] border border-white/10 text-xs font-semibold text-zinc-200 disabled:opacity-50"
            >
              <Save className="w-3.5 h-3.5 text-indigo-400" />
              Save Folder
            </button>
            <button
              type="button"
              disabled={backupBusy || !backupFolderInput.trim()}
              onClick={() => void handleSaveBackupFolder(true)}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-xs font-bold text-white disabled:opacity-50"
            >
              <FolderSync className="w-3.5 h-3.5" />
              Write Backup to Folder Now
            </button>
          </div>
          <div className="text-[11px] text-zinc-400 flex items-center gap-1.5">
            <Lock className="w-3.5 h-3.5 text-emerald-400 flex-shrink-0" />
            <span>
              <strong className="text-zinc-200">Automatic Exit Sync:</strong> Whenever you quit Streamer Kit cleanly, your latest
              configuration is atomically written to <span className="font-mono">streamer-kit-backup.json</span> in this folder.
            </span>
          </div>
        </div>

        {backupMsg && (
          <div
            className={`px-3.5 py-2.5 rounded-lg border text-xs flex items-center gap-2 ${
              backupMsg.ok
                ? "bg-emerald-500/10 border-emerald-500/25 text-emerald-200"
                : "bg-rose-500/10 border-rose-500/25 text-rose-200"
            }`}
          >
            {backupMsg.ok ? (
              <CheckCircle2 className="w-4 h-4 flex-shrink-0" />
            ) : (
              <AlertTriangle className="w-4 h-4 flex-shrink-0" />
            )}
            <span className="break-all">{backupMsg.text}</span>
          </div>
        )}
      </div>

      {/* SECTION 4: SOFTWARE UPDATES & ROLLBACK (MAX 2 VERSIONS + GITHUB ARCHIVE LINK) */}
      {(() => {
        const repoSlug = updateResult?.current.repo_slug || DEFAULT_REPO_SLUG;
        const allReleasesUrl = `https://github.com/${repoSlug}/releases`;
        const currentLabel = updateResult
          ? formatVersionLabel(
              updateResult.current.current_build_tag,
              undefined,
              updateResult.current.current_build_number
            )
          : "v0.1.0";
        const latestUpdate =
          updateResult?.update_available && updateResult.latest ? updateResult.latest : null;
        const allOlderReleases = (updateResult?.releases ?? []).filter(
          (r) => r.is_older && r.tag_name.trim().toLowerCase() !== "latest-build"
        );
        const rollbackReleases = allOlderReleases.slice(0, MAX_ROLLBACK_VERSIONS);
        const archivedOlderCount = Math.max(0, allOlderReleases.length - rollbackReleases.length);
        const checkedTimeLabel = updateResult?.checked_at
          ? new Date(updateResult.checked_at).toLocaleTimeString(undefined, {
              hour: "numeric",
              minute: "2-digit",
            })
          : "";

        const handleOpenAllReleases = (e: MouseEvent<HTMLAnchorElement>) => {
          if (isTauriRuntime()) {
            e.preventDefault();
            invoke("open_external_link", { url: allReleasesUrl }).catch(() => {});
          }
        };

        return (
          <div className="bg-[#1e222b] border border-white/10 rounded-xl p-5 space-y-4">
            {/* Primary Update Row — single dominant CTA, zero pill clutter */}
            <div className="flex flex-wrap items-center justify-between gap-4">
              <div className="min-w-0 space-y-1">
                <div className="text-sm font-semibold text-zinc-100">Software Updates</div>

                {checkingUpdates && !updateResult ? (
                  <div className="flex items-center gap-2 text-xs text-zinc-400">
                    <RefreshCw className="w-3.5 h-3.5 animate-spin text-indigo-400 flex-shrink-0" />
                    <span>Checking for updates...</span>
                  </div>
                ) : latestUpdate ? (
                  <div className="space-y-0.5">
                    <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs">
                      <span className="font-semibold text-emerald-300">
                        Update available: {formatVersionLabel(latestUpdate.tag_name, latestUpdate.name, latestUpdate.build_number)}
                      </span>
                      {formatReleaseSize(latestUpdate.asset_size_bytes) && (
                        <>
                          <span className="text-zinc-600" aria-hidden="true">·</span>
                          <span className="text-zinc-400 tabular-nums">
                            {formatReleaseSize(latestUpdate.asset_size_bytes)}
                          </span>
                        </>
                      )}
                      {formatReleaseDate(latestUpdate.published_at) && (
                        <>
                          <span className="text-zinc-600" aria-hidden="true">·</span>
                          <span className="text-zinc-400 tabular-nums">
                            {formatReleaseDate(latestUpdate.published_at)}
                          </span>
                        </>
                      )}
                    </div>
                    <div className="text-xs text-zinc-500 tabular-nums">
                      Installed: <span className="text-zinc-300">{currentLabel}</span>
                      {latestUpdate.notes && (
                        <>
                          <span className="mx-1.5 text-zinc-600" aria-hidden="true">·</span>
                          <button
                            type="button"
                            onClick={() => setShowReleaseNotes((v) => !v)}
                            className="text-indigo-400 hover:text-indigo-300 transition-colors"
                          >
                            {showReleaseNotes ? "Hide release notes" : "What\u2019s new"}
                          </button>
                        </>
                      )}
                    </div>
                  </div>
                ) : (
                  <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-zinc-400 tabular-nums">
                    <span className="inline-flex items-center gap-1.5 text-emerald-300 font-medium">
                      <CheckCircle2 className="w-3.5 h-3.5 flex-shrink-0" />
                      Up to date
                    </span>
                    <span className="text-zinc-600" aria-hidden="true">·</span>
                    <span className="text-zinc-200">{currentLabel}</span>
                    {checkedTimeLabel && (
                      <>
                        <span className="text-zinc-600" aria-hidden="true">·</span>
                        <span className="text-zinc-500">Checked {checkedTimeLabel}</span>
                      </>
                    )}
                  </div>
                )}
              </div>

              <div className="flex items-center gap-2 shrink-0">
                {latestUpdate ? (
                  <>
                    <button
                      type="button"
                      disabled={installingTag !== null}
                      onClick={() => installVersion(latestUpdate)}
                      className="inline-flex items-center gap-1.5 px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-xs font-semibold text-white transition-colors whitespace-nowrap shrink-0 disabled:opacity-50"
                    >
                      <Download className="w-3.5 h-3.5" />
                      {installingTag === latestUpdate.tag_name
                        ? "Downloading..."
                        : "Update & Restart"}
                    </button>
                    <button
                      type="button"
                      disabled={checkingUpdates || installingTag !== null}
                      onClick={() => checkForUpdates()}
                      title="Check for updates"
                      aria-label="Check for updates"
                      className="p-2 rounded-lg bg-[#252a34] hover:bg-[#303643] border border-white/10 text-zinc-300 transition-colors disabled:opacity-50"
                    >
                      <RefreshCw className={`w-3.5 h-3.5 ${checkingUpdates ? "animate-spin text-indigo-400" : ""}`} />
                    </button>
                  </>
                ) : (
                  <button
                    type="button"
                    disabled={checkingUpdates || installingTag !== null}
                    onClick={() => checkForUpdates()}
                    className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg bg-[#252a34] hover:bg-[#303643] border border-white/10 text-xs font-semibold text-zinc-200 transition-colors whitespace-nowrap shrink-0 disabled:opacity-50"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 text-indigo-400 ${checkingUpdates ? "animate-spin" : ""}`} />
                    {checkingUpdates ? "Checking..." : "Check for Updates"}
                  </button>
                )}
              </div>
            </div>

            {/* Expandable Release Notes for Latest Update */}
            {latestUpdate && showReleaseNotes && latestUpdate.notes && (
              <div className="pt-3 border-t border-white/5 text-xs text-zinc-300 whitespace-pre-line leading-relaxed">
                {latestUpdate.notes}
              </div>
            )}

            {/* Transient Status / Error Feedback */}
            {updateStatusMsg && (
              <div
                className={`px-3.5 py-2.5 rounded-lg border text-xs flex items-center gap-2 ${
                  updateStatusMsg.ok
                    ? "bg-emerald-500/10 border-emerald-500/25 text-emerald-200"
                    : "bg-rose-500/10 border-rose-500/25 text-rose-200"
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

            {/* Quiet Rollback Disclosure (strictly capped to last 2 versions) + Full Archive Link */}
            <div className="pt-3.5 border-t border-white/5 space-y-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <button
                  type="button"
                  onClick={() => {
                    setShowRollbackHistory((v) => !v);
                    setConfirmRollbackTag(null);
                  }}
                  className="inline-flex items-center gap-1.5 text-xs font-medium text-zinc-300 hover:text-zinc-100 transition-colors"
                >
                  {showRollbackHistory ? (
                    <ChevronDown className="w-3.5 h-3.5 text-zinc-400" />
                  ) : (
                    <ChevronRight className="w-3.5 h-3.5 text-zinc-400" />
                  )}
                  <span>Roll back to a previous version</span>
                  <span className="text-zinc-600" aria-hidden="true">·</span>
                  <span className="text-zinc-500 font-normal tabular-nums">
                    {rollbackReleases.length > 0
                      ? `Last ${rollbackReleases.length} ${rollbackReleases.length === 1 ? "build" : "builds"}`
                      : "Up to 2 versions back"}
                  </span>
                </button>

                <a
                  href={allReleasesUrl}
                  target="_blank"
                  rel="noopener noreferrer"
                  onClick={handleOpenAllReleases}
                  className="inline-flex items-center gap-1 text-xs font-medium text-indigo-400 hover:text-indigo-300 transition-colors whitespace-nowrap shrink-0"
                >
                  <span>All releases on GitHub</span>
                  <ExternalLink className="w-3 h-3" />
                </a>
              </div>

              {showRollbackHistory && (
                <div className="pt-1 space-y-2">
                  {rollbackReleases.length === 0 ? (
                    <div className="text-xs text-zinc-500 py-1.5">
                      No earlier builds are available for quick rollback right now.
                    </div>
                  ) : (
                    <div className="divide-y divide-white/5 border-t border-white/5">
                      {rollbackReleases.map((rel) => {
                        const isBusy = installingTag === rel.tag_name;
                        const isConfirming = confirmRollbackTag === rel.tag_name;
                        const label = formatVersionLabel(rel.tag_name, rel.name, rel.build_number);
                        const dateLabel = formatReleaseDate(rel.published_at);
                        const sizeLabel = formatReleaseSize(rel.asset_size_bytes);

                        return (
                          <div
                            key={rel.tag_name}
                            className="py-2.5 flex items-center justify-between gap-3 text-xs"
                          >
                            <div className="min-w-0 flex flex-wrap items-center gap-x-2 gap-y-0.5 tabular-nums">
                              <span className="font-medium text-zinc-200">{label}</span>
                              {dateLabel && (
                                <>
                                  <span className="text-zinc-600" aria-hidden="true">·</span>
                                  <span className="text-zinc-500">{dateLabel}</span>
                                </>
                              )}
                              {sizeLabel && (
                                <>
                                  <span className="text-zinc-600" aria-hidden="true">·</span>
                                  <span className="text-zinc-500">{sizeLabel}</span>
                                </>
                              )}
                            </div>

                            <div className="flex items-center gap-1.5 shrink-0">
                              {isConfirming ? (
                                <>
                                  <button
                                    type="button"
                                    disabled={installingTag !== null}
                                    onClick={() => installVersion(rel)}
                                    className="px-2.5 py-1 rounded-md bg-amber-600 hover:bg-amber-500 text-xs font-semibold text-white transition-colors whitespace-nowrap disabled:opacity-50"
                                  >
                                    {isBusy ? "Installing..." : "Confirm"}
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => setConfirmRollbackTag(null)}
                                    className="px-2 py-1 rounded-md text-xs text-zinc-400 hover:text-zinc-200 transition-colors whitespace-nowrap"
                                  >
                                    Cancel
                                  </button>
                                </>
                              ) : (
                                <button
                                  type="button"
                                  disabled={installingTag !== null}
                                  onClick={() => setConfirmRollbackTag(rel.tag_name)}
                                  className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-white/5 hover:bg-white/10 border border-white/10 text-xs font-medium text-zinc-300 hover:text-zinc-100 transition-colors whitespace-nowrap disabled:opacity-50"
                                >
                                  <RotateCcw className="w-3 h-3 text-zinc-400" />
                                  {isBusy ? "Rolling back..." : "Roll back"}
                                </button>
                              )}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}

                  <div className="pt-1 text-[11px] text-zinc-500">
                    {archivedOlderCount > 0 ? (
                      <>
                        Looking for an earlier version? {archivedOlderCount} older{" "}
                        {archivedOlderCount === 1 ? "release is" : "releases are"} available on{" "}
                      </>
                    ) : (
                      <>Looking for older installers or portable builds? Download any past version on </>
                    )}
                    <a
                      href={allReleasesUrl}
                      target="_blank"
                      rel="noopener noreferrer"
                      onClick={handleOpenAllReleases}
                      className="text-indigo-400 hover:text-indigo-300 underline underline-offset-2"
                    >
                      GitHub Releases
                    </a>
                    .
                  </div>
                </div>
              )}
            </div>
          </div>
        );
      })()}
    </div>
  );
}
