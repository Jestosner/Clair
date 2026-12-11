import { useEffect, useState } from "react";
import { Download, KeyRound, Save, ShieldCheck, Trash2, Volume2, Zap } from "lucide-react";

import { clairApi, downloadTextFile, parseCommandError } from "../lib/api";
import type {
  ApiKeyStatus,
  AppSettings,
  AudioStatus,
  PrimaryAiProvider,
} from "../types/clair";
import { LANGUAGE_OPTIONS } from "../types/clair";

export function SettingsTab() {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [keyStatus, setKeyStatus] = useState<ApiKeyStatus | null>(null);
  const [groqKeyStatus, setGroqKeyStatus] = useState<ApiKeyStatus | null>(null);
  const [audioStatus, setAudioStatus] = useState<AudioStatus | null>(null);
  const [apiKeyInput, setApiKeyInput] = useState("");
  const [groqKeyInput, setGroqKeyInput] = useState("");
  const [fallbackModelsInput, setFallbackModelsInput] = useState("");
  const [notice, setNotice] = useState<{ kind: "ok" | "err"; text: string } | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    void Promise.all([
      clairApi.getSettings(),
      clairApi.getApiKeyStatus(),
      clairApi.getGroqApiKeyStatus(),
      clairApi.getAudioStatus(),
    ]).then(([s, k, gk, a]) => {
      setSettings(s);
      setFallbackModelsInput(s.gemini_fallback_models.join(", "));
      setKeyStatus(k);
      setGroqKeyStatus(gk);
      setAudioStatus(a);
    });
  }, []);

  const handleSaveKey = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!apiKeyInput.trim()) return;
    try {
      const updated = await clairApi.setApiKey(apiKeyInput.trim());
      setKeyStatus(updated);
      setApiKeyInput("");
      setNotice({
        kind: "ok",
        text: "Gemini API key stored securely in Windows Credential Manager.",
      });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  const handleDeleteKey = async () => {
    try {
      const updated = await clairApi.deleteApiKey();
      setKeyStatus(updated);
      setNotice({ kind: "ok", text: "Gemini API key removed from Credential Manager." });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  const handleSaveGroqKey = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!groqKeyInput.trim()) return;
    try {
      const updated = await clairApi.setGroqApiKey(groqKeyInput.trim());
      setGroqKeyStatus(updated);
      setGroqKeyInput("");
      setNotice({
        kind: "ok",
        text: "Groq API key stored securely in Windows Credential Manager.",
      });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  const handleDeleteGroqKey = async () => {
    try {
      const updated = await clairApi.deleteGroqApiKey();
      setGroqKeyStatus(updated);
      setNotice({ kind: "ok", text: "Groq API key removed from Credential Manager." });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  const handleSaveSettings = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!settings) return;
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
      setNotice({ kind: "ok", text: "Settings saved and failover chain updated." });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    } finally {
      setSaving(false);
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

  const handleExportCsv = async () => {
    try {
      const csv = await clairApi.exportCardsAnkiCsv();
      const date = new Date().toISOString().slice(0, 10);
      downloadTextFile(`clair-anki-${date}.csv`, csv, "text/csv;charset=utf-8");
      setNotice({ kind: "ok", text: "Downloaded Anki-compatible CSV." });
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

  if (!settings) {
    return <div className="text-xs text-slate-500">Loading settings…</div>;
  }

  return (
    <div className="max-w-2xl space-y-6">
      {notice && (
        <div
          className={`rounded-xl border px-4 py-2.5 text-xs font-medium ${
            notice.kind === "ok"
              ? "border-emerald-200 bg-emerald-50 text-emerald-800 dark:border-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-200"
              : "border-rose-200 bg-rose-50 text-rose-800 dark:border-rose-900 dark:bg-rose-950/60 dark:text-rose-200"
          }`}
        >
          {notice.text}
        </div>
      )}

      {/* Gemini API Key (Windows Credential Manager) */}
      <section className="space-y-3 rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900">
        <div className="flex items-center justify-between">
          <h3 className="flex items-center gap-2 text-sm font-semibold">
            <KeyRound className="h-4 w-4 text-indigo-500" />
            Google Gemini API Key
          </h3>
          {keyStatus?.configured && (
            <span className="inline-flex items-center gap-1 rounded-full bg-emerald-50 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-700 dark:bg-emerald-950/70 dark:text-emerald-300">
              <ShieldCheck className="h-3.5 w-3.5" />
              Stored ({keyStatus.maskedPreview})
            </span>
          )}
        </div>

        <p className="text-xs leading-relaxed text-slate-500 dark:text-slate-400">
          Get a free API key from{" "}
          <span className="font-mono text-indigo-600 dark:text-indigo-400">
            aistudio.google.com/apikey
          </span>
          . Your key is encrypted in Windows Credential Manager and never written to SQLite or
          plaintext files.
        </p>

        <form onSubmit={handleSaveKey} className="flex gap-2">
          <input
            type="password"
            value={apiKeyInput}
            onChange={(e) => setApiKeyInput(e.target.value)}
            placeholder={
              keyStatus?.configured ? "Paste new key to replace existing…" : "AIzaSy…"
            }
            className="flex-1 rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950"
          />
          <button
            type="submit"
            className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-700"
          >
            Save Key
          </button>
          {keyStatus?.configured && (
            <button
              type="button"
              onClick={() => void handleDeleteKey()}
              title="Remove stored API key"
              className="rounded-xl border border-slate-200 px-3 py-2 text-slate-500 hover:border-rose-200 hover:text-rose-600 dark:border-slate-700"
            >
              <Trash2 className="h-4 w-4" />
            </button>
          )}
        </form>
      </section>

      {/* Groq API Key (Fast Free-Tier Failover) */}
      <section className="space-y-3 rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900">
        <div className="flex items-center justify-between">
          <h3 className="flex items-center gap-2 text-sm font-semibold">
            <Zap className="h-4 w-4 text-amber-500" />
            Groq API Key (Fast Free-Tier Failover)
          </h3>
          {groqKeyStatus?.configured && (
            <span className="inline-flex items-center gap-1 rounded-full bg-emerald-50 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-700 dark:bg-emerald-950/70 dark:text-emerald-300">
              <ShieldCheck className="h-3.5 w-3.5" />
              Stored ({groqKeyStatus.maskedPreview})
            </span>
          )}
        </div>

        <p className="text-xs leading-relaxed text-slate-500 dark:text-slate-400">
          Optional free key from{" "}
          <button
            type="button"
            onClick={() => void clairApi.openExternalUrl("https://console.groq.com/keys")}
            className="font-mono text-indigo-600 underline hover:text-indigo-500 dark:text-indigo-400"
          >
            console.groq.com/keys
          </button>
          . When Gemini hits rate limits or high traffic, Clair automatically fails over to Groq
          (or you can make Groq your primary below).
        </p>

        <form onSubmit={handleSaveGroqKey} className="flex gap-2">
          <input
            type="password"
            value={groqKeyInput}
            onChange={(e) => setGroqKeyInput(e.target.value)}
            placeholder={
              groqKeyStatus?.configured ? "Paste new Groq key to replace existing…" : "gsk_…"
            }
            className="flex-1 rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950"
          />
          <button
            type="submit"
            className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-700"
          >
            Save Key
          </button>
          {groqKeyStatus?.configured && (
            <button
              type="button"
              onClick={() => void handleDeleteGroqKey()}
              title="Remove stored Groq API key"
              className="rounded-xl border border-slate-200 px-3 py-2 text-slate-500 hover:border-rose-200 hover:text-rose-600 dark:border-slate-700"
            >
              <Trash2 className="h-4 w-4" />
            </button>
          )}
        </form>
      </section>

      {/* Languages, Hotkey, Model Failover & System Preferences */}
      <form
        onSubmit={handleSaveSettings}
        className="space-y-4 rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900"
      >
        <h3 className="text-sm font-semibold">Language &amp; Desktop Preferences</h3>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <label className="space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
            Learning Language (Source)
            <select
              value={settings.source_lang}
              onChange={(e) => setSettings({ ...settings, source_lang: e.target.value })}
              className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            >
              {LANGUAGE_OPTIONS.map((opt) => (
                <option key={opt.code} value={opt.code}>
                  {opt.label}
                </option>
              ))}
            </select>
          </label>

          <label className="space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
            Explanation Language (Target)
            <select
              value={settings.target_lang}
              onChange={(e) => setSettings({ ...settings, target_lang: e.target.value })}
              className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            >
              {LANGUAGE_OPTIONS.map((opt) => (
                <option key={opt.code} value={opt.code}>
                  {opt.label}
                </option>
              ))}
            </select>
          </label>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <label className="space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
            Global Lookup Hotkey
            <input
              type="text"
              value={settings.hotkey}
              onChange={(e) => setSettings({ ...settings, hotkey: e.target.value })}
              placeholder="Ctrl+Alt+T"
              className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 font-mono text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </label>

          <label className="space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
            Primary AI Provider
            <select
              value={settings.primary_provider}
              onChange={(e) =>
                setSettings({
                  ...settings,
                  primary_provider: e.target.value as PrimaryAiProvider,
                })
              }
              className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            >
              <option value="gemini">Gemini first → Groq failover</option>
              <option value="groq">Groq first → Gemini failover</option>
            </select>
          </label>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <label className="space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
            Primary Gemini Model
            <input
              type="text"
              value={settings.gemini_model}
              onChange={(e) => setSettings({ ...settings, gemini_model: e.target.value })}
              className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 font-mono text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </label>

          <label className="space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
            Groq Model ID
            <input
              type="text"
              value={settings.groq_model}
              onChange={(e) => setSettings({ ...settings, groq_model: e.target.value })}
              placeholder="llama-3.3-70b-versatile"
              className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 font-mono text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </label>
        </div>

        <label className="block space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
          Automatic Gemini Fallback Models (comma-separated, tried on 429 / 503 high traffic)
          <input
            type="text"
            value={fallbackModelsInput}
            onChange={(e) => setFallbackModelsInput(e.target.value)}
            placeholder="gemini-3.8-flash, gemini-3.5-flash-lite"
            className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 font-mono text-xs dark:border-slate-700 dark:bg-slate-950"
          />
        </label>

        <label className="block space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
          Max Highlighted Characters Guardrail
          <input
            type="number"
            min={100}
            max={10000}
            value={settings.max_selection_chars}
            onChange={(e) =>
              setSettings({
                ...settings,
                max_selection_chars: Math.max(100, Number(e.target.value) || 1500),
              })
            }
            className="w-40 rounded-xl border border-slate-200 bg-slate-50 px-3 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950"
          />
        </label>

        <div className="space-y-2.5 border-t border-slate-100 pt-3 dark:border-slate-800">
          <label className="flex items-center justify-between text-xs">
            <span className="font-medium text-slate-700 dark:text-slate-200">
              Launch Clair automatically as a background service at Windows sign-in
            </span>
            <input
              type="checkbox"
              checked={settings.launch_at_startup}
              onChange={(e) =>
                setSettings({ ...settings, launch_at_startup: e.target.checked })
              }
              className="h-4 w-4 accent-indigo-600"
            />
          </label>

          <label className="flex items-center justify-between text-xs">
            <span className="font-medium text-slate-700 dark:text-slate-200">
              Start silently minimized in the system tray (no window on launch)
            </span>
            <input
              type="checkbox"
              checked={settings.start_minimized}
              onChange={(e) =>
                setSettings({ ...settings, start_minimized: e.target.checked })
              }
              className="h-4 w-4 accent-indigo-600"
            />
          </label>

          <div className="flex items-center justify-between text-xs">
            <label className="flex items-center gap-2 font-medium text-slate-700 dark:text-slate-200">
              <input
                type="checkbox"
                checked={settings.daily_reminder_enabled}
                onChange={(e) =>
                  setSettings({ ...settings, daily_reminder_enabled: e.target.checked })
                }
                className="h-4 w-4 accent-indigo-600"
              />
              Gentle daily review notification (when cards are due)
            </label>
            <select
              disabled={!settings.daily_reminder_enabled}
              value={settings.daily_reminder_hour}
              onChange={(e) =>
                setSettings({ ...settings, daily_reminder_hour: Number(e.target.value) })
              }
              className="rounded-lg border border-slate-200 bg-slate-50 px-2 py-1 text-xs disabled:opacity-40 dark:border-slate-700 dark:bg-slate-950"
            >
              {Array.from({ length: 24 }, (_, hr) => (
                <option key={hr} value={hr}>
                  {String(hr).padStart(2, "0")}:00
                </option>
              ))}
            </select>
          </div>
        </div>

        <div className="flex justify-end pt-2">
          <button
            type="submit"
            disabled={saving}
            className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-700 disabled:opacity-50"
          >
            <Save className="h-3.5 w-3.5" />
            {saving ? "Saving…" : "Save Preferences"}
          </button>
        </div>
      </form>

      {/* Authentic Pronunciation & Local Audio Cache */}
      <section className="space-y-3 rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900">
        <div className="flex items-center justify-between">
          <h3 className="flex items-center gap-2 text-sm font-semibold">
            <Volume2 className="h-4 w-4 text-indigo-500" />
            Human Pronunciation &amp; Offline Audio
          </h3>
          {audioStatus && (
            <span className="rounded-full bg-slate-100 px-2.5 py-0.5 text-[11px] font-medium text-slate-600 dark:bg-slate-800 dark:text-slate-300">
              {audioStatus.cache.clipCount} cached (
              {(audioStatus.cache.totalBytes / 1024).toFixed(1)} KB)
            </span>
          )}
        </div>

        <p className="text-xs leading-relaxed text-slate-500 dark:text-slate-400">
          Clair uses <strong>zero LLM tokens</strong> for audio: it checks your local cache first,
          fetches CC-licensed native human recordings from{" "}
          <strong>Lingua Libre / Wikimedia Commons</strong>, optionally synthesizes full sentences
          offline with <strong>Piper ONNX</strong>, and offers real YouTube clips via{" "}
          <strong>YouGlish</strong>.
        </p>

        {audioStatus && (
          <div className="rounded-xl border border-slate-200/80 bg-slate-50 p-3 text-xs dark:border-slate-800 dark:bg-slate-950">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-slate-700 dark:text-slate-200">
                Optional Local Neural TTS (Piper ONNX)
              </span>
              <span
                className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                  audioStatus.piper.binaryFound && audioStatus.piper.voiceModelFound
                    ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300"
                    : "bg-slate-200 text-slate-600 dark:bg-slate-800 dark:text-slate-300"
                }`}
              >
                {audioStatus.piper.binaryFound && audioStatus.piper.voiceModelFound
                  ? `Active (${audioStatus.piper.activeModel})`
                  : "Not installed (optional)"}
              </span>
            </div>
            <p className="mt-1 text-[11px] leading-relaxed text-slate-500 dark:text-slate-400">
              Run <code className="font-mono">.\scripts\install-voice.ps1 -Lang fr</code> (or
              drop <code className="font-mono">piper.exe</code> +{" "}
              <code className="font-mono">fr_FR-siwis-medium.onnx</code> into{" "}
              <code className="font-mono break-all">{audioStatus.piper.voicesDir}</code>) for
              natural offline neural speech on every sentence.
            </p>
          </div>
        )}

        <div className="flex justify-end">
          <button
            type="button"
            onClick={() => void handleClearAudioCache()}
            disabled={!audioStatus || audioStatus.cache.clipCount === 0}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-slate-50 px-3 py-1.5 text-xs font-medium text-slate-600 hover:border-rose-200 hover:text-rose-600 disabled:opacity-40 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300"
          >
            <Trash2 className="h-3.5 w-3.5" />
            Clear Audio Cache
          </button>
        </div>
      </section>

      {/* Data Ownership & Anki Export */}
      <section className="space-y-3 rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900">
        <h3 className="text-sm font-semibold">Data Portability &amp; Backups</h3>
        <p className="text-xs text-slate-500 dark:text-slate-400">
          All flashcards and FSRS memory live locally in{" "}
          <span className="font-mono">%APPDATA%\Clair\clair.db</span>. Export anytime with zero
          lock-in.
        </p>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() => void handleExportCsv()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-slate-50 px-3.5 py-2 text-xs font-semibold text-slate-700 hover:border-indigo-300 hover:text-indigo-700 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200"
          >
            <Download className="h-3.5 w-3.5" />
            Export Anki CSV
          </button>
          <button
            type="button"
            onClick={() => void handleExportJson()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-slate-50 px-3.5 py-2 text-xs font-semibold text-slate-700 hover:border-indigo-300 hover:text-indigo-700 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200"
          >
            <Download className="h-3.5 w-3.5" />
            Export Full JSON Backup
          </button>
        </div>
      </section>
    </div>
  );
}
