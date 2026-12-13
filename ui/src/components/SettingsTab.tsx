import { useEffect, useState } from "react";
import { Check, ChevronDown, Copy, Download, KeyRound, Zap } from "lucide-react";

import { clairApi, downloadTextFile, parseCommandError } from "../lib/api";
import type {
  ApiKeyStatus,
  AppSettings,
  AudioStatus,
  PrimaryAiProvider,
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
  "llama-3.3-70b-versatile",
  "llama-3.1-8b-instant",
  "mixtral-8x7b-32768",
];

export function SettingsTab({ onSettingsSaved }: { onSettingsSaved: () => void }) {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [keyStatus, setKeyStatus] = useState<ApiKeyStatus | null>(null);
  const [groqKeyStatus, setGroqKeyStatus] = useState<ApiKeyStatus | null>(null);
  const [audioStatus, setAudioStatus] = useState<AudioStatus | null>(null);
  const [apiKeyInput, setApiKeyInput] = useState("");
  const [groqKeyInput, setGroqKeyInput] = useState("");
  const [fallbackModelsInput, setFallbackModelsInput] = useState("");
  const [notice, setNotice] = useState<{ kind: "ok" | "err"; text: string } | null>(null);
  const [saving, setSaving] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [copiedCmd, setCopiedCmd] = useState(false);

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
      })
      .catch((err) => {
        setNotice({ kind: "err", text: parseCommandError(err).message });
      });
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
      const nextAudio = await clairApi.getAudioStatus(saved.source_lang);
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
  const activeModels = isGroq ? GROQ_MODEL_PRESETS : GEMINI_MODEL_PRESETS;
  const activeModelValue = isGroq ? settings.groq_model : settings.gemini_model;
  const modelOptions = activeModels.includes(activeModelValue)
    ? activeModels
    : [activeModelValue, ...activeModels];
  const installCmd = `.\\scripts\\install-voice.ps1 -Lang ${settings.source_lang}`;
  const piperActive = Boolean(
    audioStatus?.piper.binaryFound && audioStatus?.piper.voiceModelFound,
  );

  const handleCopyInstallCmd = async () => {
    try {
      await navigator.clipboard.writeText(installCmd);
      setCopiedCmd(true);
      setTimeout(() => setCopiedCmd(false), 1800);
    } catch {
      setNotice({ kind: "err", text: "Could not copy command to clipboard." });
    }
  };

  return (
    <div className="flex flex-col gap-[10px] px-[40px] pt-[16px] pb-[24px]">
      {/* Page Header */}
      <div className="flex items-center justify-between gap-[12px]">
        <h1 className="text-[22px] font-bold leading-[28px] tracking-[-0.4px] text-[var(--clair-text-primary)]">
          Settings
        </h1>
        {notice && (
          <span
            className={`rounded-[6px] px-[10px] py-[4px] text-[11px] font-medium ${
              notice.kind === "ok"
                ? "bg-[var(--clair-bg-emerald-soft)] text-[var(--clair-text-emerald)]"
                : "bg-[var(--clair-bg-rose-soft)] text-[var(--clair-text-rose)]"
            }`}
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
        <h2 className="text-[11px] font-semibold leading-[15px] tracking-[0.7px] text-[var(--clair-text-muted)] uppercase">
          LANGUAGE &amp; SHORTCUT
        </h2>

        <div className="grid grid-cols-1 gap-[10px] sm:grid-cols-[1fr_1fr_170px]">
          <label className="flex flex-col gap-[4px]">
            <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
              Learning language
            </span>
            <div className="relative h-[38px]">
              <select
                value={settings.source_lang}
                onChange={(e) => patchSettings({ source_lang: e.target.value })}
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

      {/* 3. AI PROVIDER & MODEL (Figma Proto / 08a & 08b) */}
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
          <label className="flex flex-col gap-[4px]">
            <span className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
              {isGroq ? "Groq model" : "Gemini model"}
            </span>
            <div className="relative h-[38px]">
              <select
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
                    {model}
                  </option>
                ))}
              </select>
              <ChevronDown className="pointer-events-none absolute top-1/2 right-[12px] size-[15px] -translate-y-1/2 text-[var(--clair-text-muted)]" />
            </div>
          </label>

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

        {/* Fallback chain configuration & failover status (compact) */}
        {!isGroq && (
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
        )}

        {keyStatus?.configured && groqKeyStatus?.configured && (
          <p className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-emerald)]">
            Automatic failover active:{" "}
            {isGroq ? "Groq → Google Gemini" : "Google Gemini → Groq"}
          </p>
        )}
      </section>

      {/* 4. HUMAN PRONUNCIATION & OFFLINE VOICE */}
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
                ? `Piper voice: ${audioStatus?.piper.activeModel ?? "Active"}`
                : "Piper voice: Not installed"}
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

        <button
          type="button"
          onClick={() => void handleCopyInstallCmd()}
          className="flex w-full items-center justify-between rounded-[8px] border border-[var(--clair-border-brand)] bg-[var(--clair-bg-canvas)] px-[10px] py-[6px] text-left transition-colors hover:border-[var(--clair-border-brand-focus)]"
        >
          <span className="truncate font-mono text-[10px] font-medium leading-[14px] text-[var(--clair-text-brand)]">
            Install voice:&nbsp;&nbsp;{installCmd}
          </span>
          {copiedCmd ? (
            <Check className="size-[13px] shrink-0 text-[var(--clair-text-emerald)]" />
          ) : (
            <Copy className="size-[13px] shrink-0 text-[var(--clair-text-brand)]" />
          )}
        </button>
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
