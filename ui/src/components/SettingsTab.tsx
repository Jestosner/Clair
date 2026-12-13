import { useCallback, useEffect, useState } from "react";
import {
  Check,
  ChevronDown,
  Download,
  KeyRound,
  Loader2,
  RefreshCw,
  Trash2,
  Zap,
} from "lucide-react";

import { clairApi, downloadTextFile, parseCommandError } from "../lib/api";
import type {
  ApiKeyStatus,
  AppSettings,
  AudioStatus,
  PrimaryAiProvider,
  VoiceInstallProgress,
} from "../types/clair";
import { LANGUAGE_OPTIONS } from "../types/clair";
import { ToggleSwitch } from "./BrandMark";

const GEMINI_MODEL_PRESETS = [
  "gemini-4-hydrogen",
  "gemini-3.8-flash",
  "gemini-3.5-flash-lite",
  "gemini-2.5-flash",
];

const GROQ_MODEL_PRESETS = [
  "qwen/qwen3.8-27b",
  "openai/gpt-oss-120b",
  "openai/gpt-oss-20b",
];

const GROQ_MODEL_LABELS: Record<string, string> = {
  "qwen/qwen3.8-27b": "qwen/qwen3.8-27b · Qwen 3.8 27B (Recommended)",
  "openai/gpt-oss-120b": "openai/gpt-oss-120b · GPT-OSS 120B",
  "openai/gpt-oss-20b": "openai/gpt-oss-20b · GPT-OSS 20B (Ultra-fast)",
};

function formatGroqModelLabel(modelId: string): string {
  return GROQ_MODEL_LABELS[modelId] ?? modelId;
}

function formatMegabytes(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function SettingsTab({ onSettingsSaved }: { onSettingsSaved: () => void }) {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [keyStatus, setKeyStatus] = useState<ApiKeyStatus | null>(null);
  const [groqKeyStatus, setGroqKeyStatus] = useState<ApiKeyStatus | null>(null);
  const [audioStatus, setAudioStatus] = useState<AudioStatus | null>(null);
  const [liveGroqModels, setLiveGroqModels] = useState<string[]>([]);
  const [loadingGroqModels, setLoadingGroqModels] = useState(false);
  const [apiKeyInput, setApiKeyInput] = useState("");
  const [groqKeyInput, setGroqKeyInput] = useState("");
  const [fallbackModelsInput, setFallbackModelsInput] = useState("");
  const [selectedVoiceLang, setSelectedVoiceLang] = useState("fr");
  const [installingVoice, setInstallingVoice] = useState(false);
  const [removingVoice, setRemovingVoice] = useState(false);
  const [voiceProgress, setVoiceProgress] = useState<VoiceInstallProgress | null>(null);
  const [notice, setNotice] = useState<{ kind: "ok" | "err"; text: string } | null>(null);
  const [saving, setSaving] = useState(false);
  const [dirty, setDirty] = useState(false);

  const refreshLiveGroqModels = useCallback(async (showFeedback = false) => {
    setLoadingGroqModels(true);
    try {
      const models = await clairApi.listGroqModels();
      setLiveGroqModels(models);
      if (showFeedback) {
        setNotice({
          kind: "ok",
          text: `Loaded ${models.length} active Groq ${models.length === 1 ? "model" : "models"}.`,
        });
      }
    } catch (err) {
      if (showFeedback) {
        setNotice({ kind: "err", text: parseCommandError(err).message });
      }
    } finally {
      setLoadingGroqModels(false);
    }
  }, []);

  useEffect(() => {
    void Promise.all([
      clairApi.getSettings(),
      clairApi.getApiKeyStatus(),
      clairApi.getGroqApiKeyStatus(),
      clairApi.getAudioStatus(),
    ])
      .then(([s, k, gk, a]) => {
        setSettings(s);
        setFallbackModelsInput(s.gemini_fallback_models.join(", "));
        setKeyStatus(k);
        setGroqKeyStatus(gk);
        setAudioStatus(a);
        setDirty(false);
        if (gk.configured) {
          void refreshLiveGroqModels(false);
        }
      })
      .catch((err) => {
        setNotice({ kind: "err", text: parseCommandError(err).message });
      });
  }, [refreshLiveGroqModels]);

  useEffect(() => {
    const unlistenPromise = clairApi
      .onVoiceInstallProgress((progress) => {
        setVoiceProgress(progress);
      })
      .catch(() => () => {});

    return () => {
      void unlistenPromise.then((unlisten) => unlisten());
    };
  }, []);

  const patchSettings = (patch: Partial<AppSettings>) => {
    setSettings((prev) => (prev ? { ...prev, ...patch } : prev));
    setDirty(true);
  };

  const handleSaveSettings = async () => {
    if (!settings || saving) return;
    setSaving(true);
    try {
      const parsedFallbacks = fallbackModelsInput
        .split(",")
        .map((m) => m.trim())
        .filter(Boolean);
      const nextSettings: AppSettings = {
        ...settings,
        gemini_fallback_models: parsedFallbacks,
      };
      const saved = await clairApi.updateSettings(nextSettings);
      setSettings(saved);
      setFallbackModelsInput(saved.gemini_fallback_models.join(", "));
      setDirty(false);
      const nextAudio = await clairApi.getAudioStatus();
      setAudioStatus(nextAudio);
      onSettingsSaved();
      setNotice({ kind: "ok", text: "Preferences saved." });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    } finally {
      setSaving(false);
    }
  };

  const handleSaveActiveKey = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!settings) return;
    const isGroq = settings.primary_provider === "groq";
    const raw = (isGroq ? groqKeyInput : apiKeyInput).trim();
    if (!raw) return;

    try {
      if (isGroq) {
        const updated = await clairApi.setGroqApiKey(raw);
        setGroqKeyStatus(updated);
        setGroqKeyInput("");
        setNotice({ kind: "ok", text: "Groq API key stored in Windows Credential Manager." });
        void refreshLiveGroqModels(false);
      } else {
        const updated = await clairApi.setApiKey(raw);
        setKeyStatus(updated);
        setApiKeyInput("");
        setNotice({ kind: "ok", text: "Gemini API key stored in Windows Credential Manager." });
      }
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  const handleClearActiveKey = async () => {
    if (!settings) return;
    const isGroq = settings.primary_provider === "groq";
    try {
      if (isGroq) {
        const updated = await clairApi.deleteGroqApiKey();
        setGroqKeyStatus(updated);
        setLiveGroqModels([]);
        setNotice({ kind: "ok", text: "Groq API key removed." });
      } else {
        const updated = await clairApi.deleteApiKey();
        setKeyStatus(updated);
        setNotice({ kind: "ok", text: "Gemini API key removed." });
      }
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  const handleClearAudioCache = async () => {
    try {
      const nextCache = await clairApi.clearAudioCache();
      setAudioStatus((prev) => (prev ? { ...prev, cache: nextCache } : null));
      setNotice({ kind: "ok", text: "Cleared local pronunciation audio cache." });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  const handleInstallVoice = async () => {
    if (installingVoice || removingVoice) return;
    setInstallingVoice(true);
    setVoiceProgress({
      lang: selectedVoiceLang,
      stage: "Preparing download…",
      downloadedBytes: 0,
      totalBytes: null,
      percent: 2,
    });
    setNotice(null);
    try {
      const updated = await clairApi.installVoiceModel(selectedVoiceLang);
      setAudioStatus(updated);
      const installedEntry = updated.piper.availableVoices.find(
        (v) => v.lang === selectedVoiceLang,
      );
      setNotice({
        kind: "ok",
        text: `${installedEntry?.label ?? selectedVoiceLang.toUpperCase()} offline voice installed and ready.`,
      });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    } finally {
      setInstallingVoice(false);
      setVoiceProgress(null);
    }
  };

  const handleRemoveVoice = async (lang: string) => {
    if (installingVoice || removingVoice) return;
    setRemovingVoice(true);
    try {
      const updated = await clairApi.removeVoiceModel(lang);
      setAudioStatus(updated);
      setNotice({ kind: "ok", text: `Removed offline voice (${lang.toUpperCase()}).` });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    } finally {
      setRemovingVoice(false);
    }
  };

  const handleExportCsv = async () => {
    try {
      const csv = await clairApi.exportCardsAnkiCsv();
      const date = new Date().toISOString().slice(0, 10);
      downloadTextFile(`clair-anki-${date}.csv`, csv, "text/csv;charset=utf-8");
      setNotice({ kind: "ok", text: "Downloaded Anki CSV export." });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  const handleExportJson = async () => {
    try {
      const json = await clairApi.exportCardsJson();
      const date = new Date().toISOString().slice(0, 10);
      downloadTextFile(`clair-backup-${date}.json`, json, "application/json;charset=utf-8");
      setNotice({ kind: "ok", text: "Downloaded JSON backup." });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  if (!settings) {
    return (
      <div className="px-[40px] py-[28px] text-[12px] text-[var(--clair-text-muted)]">
        Loading settings…
      </div>
    );
  }

  const isGroq = settings.primary_provider === "groq";
  const activeKeyStatus = isGroq ? groqKeyStatus : keyStatus;
  const activeProviderLabel = isGroq ? "Groq" : "Gemini";

  // Merge curated active Groq presets with live models returned by Groq's `/v1/models`.
  const mergedGroqModels = Array.from(
    new Set([...GROQ_MODEL_PRESETS, ...liveGroqModels]),
  );
  const activeModels = isGroq ? mergedGroqModels : GEMINI_MODEL_PRESETS;
  const activeModelValue = isGroq ? settings.groq_model : settings.gemini_model;
  const modelOptions = activeModels.includes(activeModelValue)
    ? activeModels
    : [activeModelValue, ...activeModels];

  const availableVoices = audioStatus?.piper.availableVoices ?? [];
  const installedCatalogVoices = availableVoices.filter((v) => v.installed);
  const selectedVoiceSpec = availableVoices.find((v) => v.lang === selectedVoiceLang);
  const piperActive = Boolean(
    audioStatus?.piper.binaryFound && audioStatus?.piper.voiceModelFound,
  );

  return (
    <div className="flex flex-col gap-[10px] px-[40px] pt-[2px] pb-[24px]">
      {/* Page Header */}
      <div className="flex items-center justify-between gap-[12px]">
        <h1 className="text-[22px] font-bold leading-[28px] tracking-[-0.4px] text-[var(--clair-text-primary)]">
          Settings
        </h1>
        {notice && (
          <span
            className={`max-w-[420px] truncate rounded-[6px] px-[10px] py-[4px] text-[11px] font-medium ${
              notice.kind === "ok"
                ? "bg-[var(--clair-bg-emerald-soft)] text-[var(--clair-text-emerald)]"
                : "bg-[var(--clair-bg-rose-soft)] text-[var(--clair-text-rose)]"
            }`}
            title={notice.text}
          >
            {notice.text}
          </span>
        )}
      </div>

      {/* 1. GENERAL SETTINGS */}
      <section className="flex flex-col gap-[8px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[18px] py-[12px]">
        <div className="flex items-center justify-between">
          <h2 className="text-[11px] font-semibold leading-[15px] tracking-[0.7px] text-[var(--clair-text-muted)] uppercase">
            GENERAL SETTINGS
          </h2>
          <button
            type="button"
            disabled={saving}
            onClick={() => void handleSaveSettings()}
            className={`inline-flex items-center justify-center rounded-[8px] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] transition-colors disabled:opacity-50 ${
              dirty
                ? "bg-[var(--clair-bg-brand-solid)] text-[var(--clair-text-on-brand)] hover:bg-[var(--clair-bg-brand-hover)]"
                : "border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] text-[var(--clair-text-primary)] hover:bg-[var(--clair-bg-subtle)]"
            }`}
          >
            {saving ? "Saving…" : "Save preferences"}
          </button>
        </div>

        <div className="flex items-center justify-between gap-[12px]">
          <label
            htmlFor="max-chars-guardrail"
            className="text-[12px] leading-[18px] text-[var(--clair-text-primary)]"
          >
            Max Highlighted Characters Guardrail
          </label>
          <input
            id="max-chars-guardrail"
            type="number"
            min={100}
            max={10000}
            value={settings.max_selection_chars}
            onChange={(e) =>
              patchSettings({
                max_selection_chars: Math.max(100, Number(e.target.value) || 1500),
              })
            }
            className="h-[28px] w-[78px] rounded-[7px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[10px] text-[12px] font-medium leading-[16px] text-[var(--clair-text-primary)] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
          />
        </div>

        <div className="flex items-center justify-between gap-[12px]">
          <span className="text-[12px] leading-[18px] text-[var(--clair-text-primary)]">
            Launch Clair automatically as a background service at Windows sign-in
          </span>
          <ToggleSwitch
            checked={settings.launch_at_startup}
            onChange={(checked) => patchSettings({ launch_at_startup: checked })}
            ariaLabel="Launch Clair automatically at Windows sign-in"
          />
        </div>

        <div className="flex items-center justify-between gap-[12px]">
          <span className="text-[12px] leading-[18px] text-[var(--clair-text-primary)]">
            Start silently minimized in the system tray (no window on launch)
          </span>
          <ToggleSwitch
            checked={settings.start_minimized}
            onChange={(checked) => patchSettings({ start_minimized: checked })}
            ariaLabel="Start silently minimized in the system tray"
          />
        </div>

        <div className="flex items-center justify-between gap-[12px]">
          <span className="text-[12px] leading-[18px] text-[var(--clair-text-primary)]">
            Gentle daily review notification (when cards are due)
          </span>
          <div className="flex items-center gap-[8px]">
            {settings.daily_reminder_enabled && (
              <select
                value={settings.daily_reminder_hour}
                onChange={(e) =>
                  patchSettings({ daily_reminder_hour: Number(e.target.value) })
                }
                aria-label="Daily reminder hour"
                className="h-[24px] rounded-[6px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[6px] text-[11px] text-[var(--clair-text-secondary)] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
              >
                {Array.from({ length: 24 }, (_, hr) => (
                  <option key={hr} value={hr}>
                    {String(hr).padStart(2, "0")}:00
                  </option>
                ))}
              </select>
            )}
            <ToggleSwitch
              checked={settings.daily_reminder_enabled}
              onChange={(checked) => patchSettings({ daily_reminder_enabled: checked })}
              ariaLabel="Gentle daily review notification"
            />
          </div>
        </div>
      </section>

      {/* 2. LANGUAGE & SHORTCUT */}
      <section className="flex flex-col gap-[8px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[18px] py-[11px]">
        <div className="flex items-center justify-between">
          <h2 className="text-[11px] font-semibold leading-[15px] tracking-[0.7px] text-[var(--clair-text-muted)] uppercase">
            LANGUAGE &amp; SHORTCUT
          </h2>
          <span className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
            Source language auto-detected
          </span>
        </div>

        <div className="grid grid-cols-1 gap-[10px] sm:grid-cols-[1fr_180px]">
          <label className="flex flex-col gap-[4px]">
            <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
              Explanation language
            </span>
            <div className="relative h-[38px]">
              <select
                value={settings.target_lang}
                onChange={(e) => patchSettings({ target_lang: e.target.value })}
                className="h-full w-full appearance-none rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] pr-[30px] pl-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
              >
                {LANGUAGE_OPTIONS.map((opt) => (
                  <option key={opt.code} value={opt.code}>
                    {opt.label}
                  </option>
                ))}
              </select>
              <ChevronDown className="pointer-events-none absolute top-1/2 right-[12px] size-[15px] -translate-y-1/2 text-[var(--clair-text-muted)]" />
            </div>
          </label>

          <label className="flex flex-col gap-[4px]">
            <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
              Hotkey
            </span>
            <input
              type="text"
              value={settings.hotkey}
              onChange={(e) => patchSettings({ hotkey: e.target.value })}
              placeholder="Ctrl+Alt+T"
              className="h-[38px] w-full rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
            />
          </label>
        </div>
      </section>

      {/* 3. AI PROVIDER & MODEL */}
      <section className="flex flex-col gap-[8px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[18px] py-[11px]">
        <div className="flex flex-wrap items-center justify-between gap-[8px]">
          <h2 className="text-[11px] font-semibold leading-[15px] tracking-[0.7px] text-[var(--clair-text-muted)] uppercase">
            AI PROVIDER &amp; MODEL
          </h2>
          <div className="flex items-center gap-[6px]">
            <span
              className={`rounded-[6px] px-[8px] py-[2px] text-[10px] font-medium leading-[14px] text-[var(--clair-text-primary)] ${
                activeKeyStatus?.configured
                  ? "bg-[var(--clair-bg-emerald-soft)]"
                  : "bg-[var(--clair-bg-saffron-soft)]"
              }`}
            >
              {activeKeyStatus?.configured
                ? `${activeProviderLabel} stored · ${activeKeyStatus.maskedPreview ?? "••••"}`
                : `${activeProviderLabel} key not set`}
            </span>
            {activeKeyStatus?.configured && (
              <button
                type="button"
                onClick={() => void handleClearActiveKey()}
                className="rounded-[6px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[8px] py-[2px] text-[10px] font-medium leading-[14px] text-[var(--clair-text-secondary)] transition-colors hover:border-[var(--clair-border-rose)] hover:text-[var(--clair-text-rose)]"
              >
                Clear key
              </button>
            )}
          </div>
        </div>

        {/* Provider Selector Cards */}
        <div className="grid grid-cols-2 gap-[8px]">
          <ProviderTabButton
            active={!isGroq}
            label="Google Gemini"
            icon={KeyRound}
            onClick={() => patchSettings({ primary_provider: "gemini" as PrimaryAiProvider })}
          />
          <ProviderTabButton
            active={isGroq}
            label="Groq (Fast Failover)"
            icon={Zap}
            onClick={() => patchSettings({ primary_provider: "groq" as PrimaryAiProvider })}
          />
        </div>

        {/* Active Provider Model + API Key Row */}
        <div className="grid grid-cols-1 gap-[12px] sm:grid-cols-2">
          <div className="flex flex-col gap-[4px]">
            <div className="flex items-center justify-between">
              <label
                htmlFor="ai-model-select"
                className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]"
              >
                {isGroq ? "Groq model" : "Gemini model"}
              </label>
              {isGroq && groqKeyStatus?.configured && (
                <button
                  type="button"
                  disabled={loadingGroqModels}
                  onClick={() => void refreshLiveGroqModels(true)}
                  className="inline-flex items-center gap-[4px] text-[10px] font-medium leading-[14px] text-[var(--clair-text-brand)] hover:underline disabled:opacity-50"
                >
                  <RefreshCw
                    className={`size-[10px] ${loadingGroqModels ? "animate-spin" : ""}`}
                  />
                  Refresh models
                </button>
              )}
            </div>
            <div className="relative h-[38px]">
              <select
                id="ai-model-select"
                value={activeModelValue}
                onChange={(e) =>
                  patchSettings(
                    isGroq ? { groq_model: e.target.value } : { gemini_model: e.target.value },
                  )
                }
                className="h-full w-full appearance-none rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] pr-[30px] pl-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
              >
                {modelOptions.map((model) => (
                  <option key={model} value={model}>
                    {isGroq ? formatGroqModelLabel(model) : model}
                  </option>
                ))}
              </select>
              <ChevronDown className="pointer-events-none absolute top-1/2 right-[12px] size-[15px] -translate-y-1/2 text-[var(--clair-text-muted)]" />
            </div>
          </div>

          <form onSubmit={handleSaveActiveKey} className="flex flex-col gap-[4px]">
            <div className="flex items-center justify-between">
              <span className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
                {isGroq ? "Groq API key" : "Gemini API key"}
              </span>
              <button
                type="button"
                onClick={() =>
                  void clairApi.openExternalUrl(
                    isGroq
                      ? "https://console.groq.com/keys"
                      : "https://aistudio.google.com/apikey",
                  )
                }
                className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-brand)] hover:underline"
              >
                Get free key ↗
              </button>
            </div>
            <div className="flex items-center gap-[6px]">
              <input
                type="password"
                value={isGroq ? groqKeyInput : apiKeyInput}
                onChange={(e) =>
                  isGroq ? setGroqKeyInput(e.target.value) : setApiKeyInput(e.target.value)
                }
                placeholder={isGroq ? "Paste gsk_… API key" : "Paste AIzaSy… API key"}
                className="h-[38px] min-w-0 flex-1 rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] placeholder:text-[var(--clair-text-muted)] focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
              />
              <button
                type="submit"
                className="inline-flex h-[38px] shrink-0 items-center justify-center rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-primary)] transition-colors hover:bg-[var(--clair-bg-subtle)]"
              >
                Save
              </button>
            </div>
          </form>
        </div>

        {/* Fallback chain configuration & failover status */}
        {!isGroq ? (
          <label className="flex items-center justify-between gap-[10px] pt-[2px]">
            <span className="shrink-0 text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
              Auto-fallback models
            </span>
            <input
              type="text"
              value={fallbackModelsInput}
              onChange={(e) => {
                setFallbackModelsInput(e.target.value);
                setDirty(true);
              }}
              placeholder="gemini-3.8-flash, gemini-3.5-flash-lite"
              className="h-[28px] max-w-[420px] flex-1 rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-canvas)] px-[10px] font-mono text-[11px] text-[var(--clair-text-secondary)] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
            />
          </label>
        ) : (
          <p className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
            Automatic Groq fallback: qwen/qwen3.8-27b → openai/gpt-oss-120b → openai/gpt-oss-20b
          </p>
        )}

        {keyStatus?.configured && groqKeyStatus?.configured && (
          <p className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-emerald)]">
            Cross-provider failover active:{" "}
            {isGroq ? "Groq → Google Gemini" : "Google Gemini → Groq"}
          </p>
        )}
      </section>

      {/* 4. HUMAN PRONUNCIATION & OFFLINE VOICE (1-Click In-App Installer) */}
      <section className="flex flex-col gap-[8px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[18px] py-[11px]">
        <div className="flex flex-wrap items-center justify-between gap-[8px]">
          <h2 className="text-[11px] font-semibold leading-[15px] tracking-[0.7px] text-[var(--clair-text-muted)] uppercase">
            HUMAN PRONUNCIATION &amp; OFFLINE VOICE
          </h2>
          <div className="flex items-center gap-[6px]">
            <span
              className={`rounded-[6px] px-[8px] py-[2px] text-[10px] font-medium leading-[14px] text-[var(--clair-text-primary)] ${
                piperActive
                  ? "bg-[var(--clair-bg-emerald-soft)]"
                  : "bg-[var(--clair-bg-saffron-soft)]"
              }`}
            >
              {piperActive
                ? `${audioStatus?.piper.installedVoices.length ?? 1} offline ${
                    (audioStatus?.piper.installedVoices.length ?? 1) === 1 ? "voice" : "voices"
                  } ready`
                : "Offline voice: Not installed"}
            </span>
            <button
              type="button"
              disabled={!audioStatus || audioStatus.cache.clipCount === 0}
              onClick={() => void handleClearAudioCache()}
              title={
                audioStatus
                  ? `${audioStatus.cache.clipCount} cached clips (${(audioStatus.cache.totalBytes / 1024).toFixed(1)} KB)`
                  : "Clear cached pronunciation audio"
              }
              className="rounded-[6px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[8px] py-[2px] text-[10px] font-medium leading-[14px] text-[var(--clair-text-secondary)] transition-colors hover:border-[var(--clair-border-rose)] hover:text-[var(--clair-text-rose)] disabled:opacity-45"
            >
              Clear cache
            </button>
          </div>
        </div>

        <p className="text-[11px] leading-[15px] text-[var(--clair-text-muted)]">
          Download studio-quality offline neural voices directly inside Clair — zero scripts or
          API tokens required.
        </p>

        {/* One-Click Voice Picker + Install / Remove Action */}
        <div className="flex items-center gap-[8px]">
          <div className="relative h-[38px] min-w-0 flex-1">
            <select
              aria-label="Offline neural voice language"
              value={selectedVoiceLang}
              disabled={installingVoice}
              onChange={(e) => setSelectedVoiceLang(e.target.value)}
              className="h-full w-full appearance-none rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] pr-[30px] pl-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none disabled:opacity-60"
            >
              {availableVoices.map((voice) => (
                <option key={voice.lang} value={voice.lang}>
                  {voice.label} · ~{voice.sizeMb} MB{voice.installed ? " ✓ Installed" : ""}
                </option>
              ))}
            </select>
            <ChevronDown className="pointer-events-none absolute top-1/2 right-[12px] size-[15px] -translate-y-1/2 text-[var(--clair-text-muted)]" />
          </div>

          {selectedVoiceSpec?.installed && audioStatus?.piper.binaryFound ? (
            <button
              type="button"
              disabled={removingVoice || installingVoice}
              onClick={() => void handleRemoveVoice(selectedVoiceSpec.lang)}
              className="inline-flex h-[38px] shrink-0 items-center gap-[6px] rounded-[10px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-secondary)] transition-colors hover:border-[var(--clair-border-rose)] hover:text-[var(--clair-text-rose)] disabled:opacity-50"
            >
              <Trash2 className="size-[13px]" />
              {removingVoice ? "Removing…" : "Remove"}
            </button>
          ) : (
            <button
              type="button"
              disabled={installingVoice || removingVoice}
              onClick={() => void handleInstallVoice()}
              className="inline-flex h-[38px] shrink-0 items-center gap-[6px] rounded-[10px] bg-[var(--clair-bg-brand-solid)] px-[14px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)] disabled:opacity-60"
            >
              {installingVoice ? (
                <Loader2 className="size-[13px] animate-spin" />
              ) : (
                <Download className="size-[13px]" />
              )}
              {installingVoice ? "Installing…" : "Download voice"}
            </button>
          )}
        </div>

        {/* Live Download Progress Bar */}
        {installingVoice && voiceProgress && (
          <div className="flex flex-col gap-[4px] pt-[2px]">
            <div className="flex items-center justify-between text-[10px] font-medium leading-[14px] text-[var(--clair-text-secondary)]">
              <span>{voiceProgress.stage}</span>
              <span>
                {voiceProgress.totalBytes
                  ? `${formatMegabytes(voiceProgress.downloadedBytes)} / ${formatMegabytes(voiceProgress.totalBytes)} · `
                  : ""}
                {voiceProgress.percent}%
              </span>
            </div>
            <div className="h-[6px] w-full overflow-hidden rounded-full bg-[var(--clair-bg-subtle)]">
              <div
                className="h-full rounded-full bg-[var(--clair-bg-brand-solid)] transition-[width] duration-150"
                style={{ width: `${Math.max(4, voiceProgress.percent)}%` }}
              />
            </div>
          </div>
        )}

        {/* Installed Voice Pills */}
        {installedCatalogVoices.length > 0 && (
          <div className="flex flex-wrap items-center gap-[6px] pt-[2px]">
            {installedCatalogVoices.map((voice) => (
              <span
                key={voice.lang}
                className="inline-flex items-center gap-[4px] rounded-[6px] bg-[var(--clair-bg-emerald-soft)] px-[8px] py-[2px] text-[10px] font-medium leading-[14px] text-[var(--clair-text-emerald)]"
              >
                <Check className="size-[10px]" />
                {voice.label}
              </span>
            ))}
          </div>
        )}
      </section>

      {/* 5. DATA & BACKUPS */}
      <section className="flex flex-col gap-[5px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[18px] py-[11px]">
        <h2 className="text-[11px] font-semibold leading-[15px] tracking-[0.7px] text-[var(--clair-text-muted)] uppercase">
          DATA &amp; BACKUPS
        </h2>
        <p className="text-[11px] leading-[15px] text-[var(--clair-text-muted)]">
          All flashcards and history stay locally. Export anytime for Anki or backups.
        </p>
        <div className="flex items-center gap-[6px] pt-[4px]">
          <button
            type="button"
            onClick={() => void handleExportCsv()}
            className="inline-flex items-center gap-[6px] rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-primary)] transition-colors hover:bg-[var(--clair-bg-subtle)]"
          >
            <Download className="size-[13px]" />
            Export CSV
          </button>
          <button
            type="button"
            onClick={() => void handleExportJson()}
            className="inline-flex items-center gap-[6px] rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-primary)] transition-colors hover:bg-[var(--clair-bg-subtle)]"
          >
            <Download className="size-[13px]" />
            JSON
          </button>
        </div>
      </section>
    </div>
  );
}

function ProviderTabButton({
  active,
  label,
  icon: Icon,
  onClick,
}: {
  active: boolean;
  label: string;
  icon: typeof KeyRound;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`flex items-center gap-[8px] rounded-[12px] px-[12px] py-[8px] text-left transition-colors ${
        active
          ? "border-[1.5px] border-[var(--clair-border-brand-focus)] bg-[var(--clair-bg-brand-soft)] text-[var(--clair-text-brand)]"
          : "border border-[var(--clair-border-default)] bg-[var(--clair-bg-canvas)] text-[var(--clair-text-secondary)] hover:bg-[var(--clair-bg-subtle)]"
      }`}
    >
      <Icon className="size-[14px] shrink-0" />
      <span className="truncate text-[13px] font-semibold leading-[18px] tracking-[-0.1px]">
        {label}
      </span>
    </button>
  );
}
