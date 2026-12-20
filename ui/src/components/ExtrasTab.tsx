import { useCallback, useEffect, useState } from "react";
import {
  Check,
  ChevronDown,
  Download,
  Loader2,
  ScanText,
  Trash2,
  Volume2,
} from "lucide-react";

import { clairApi, parseCommandError } from "../lib/api";
import type {
  AudioStatus,
  OcrInstallProgress,
  OcrStatus,
  VoiceInstallProgress,
} from "../types/clair";

function formatMegabytes(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function ExtrasTab() {
  const [audioStatus, setAudioStatus] = useState<AudioStatus | null>(null);
  const [ocrStatus, setOcrStatus] = useState<OcrStatus | null>(null);
  const [loading, setLoading] = useState(true);

  // Offline neural voice installer state
  const [selectedVoiceLang, setSelectedVoiceLang] = useState("fr");
  const [installingVoice, setInstallingVoice] = useState(false);
  const [removingVoice, setRemovingVoice] = useState(false);
  const [voiceProgress, setVoiceProgress] = useState<VoiceInstallProgress | null>(null);

  // Local Screen OCR language pack installer state
  const [installingOcrLang, setInstallingOcrLang] = useState<string | null>(null);
  const [removingOcrLang, setRemovingOcrLang] = useState<string | null>(null);
  const [clearingOcr, setClearingOcr] = useState(false);
  const [ocrProgress, setOcrProgress] = useState<OcrInstallProgress | null>(null);

  const [notice, setNotice] = useState<{ kind: "ok" | "err"; text: string } | null>(null);

  const refreshStatuses = useCallback(async () => {
    try {
      const [audio, ocr] = await Promise.all([
        clairApi.getAudioStatus(),
        clairApi.getOcrStatus(),
      ]);
      setAudioStatus(audio);
      setOcrStatus(ocr);
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refreshStatuses();
    const onFocus = () => {
      void refreshStatuses();
    };
    window.addEventListener("focus", onFocus);
    return () => {
      window.removeEventListener("focus", onFocus);
    };
  }, [refreshStatuses]);

  useEffect(() => {
    const unlistenVoicePromise = clairApi
      .onVoiceInstallProgress((progress) => {
        setVoiceProgress(progress);
      })
      .catch(() => () => {});

    const unlistenOcrPromise = clairApi
      .onOcrInstallProgress((progress) => {
        setOcrProgress(progress);
      })
      .catch(() => () => {});

    return () => {
      void unlistenVoicePromise.then((unlisten) => unlisten());
      void unlistenOcrPromise.then((unlisten) => unlisten());
    };
  }, []);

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
    setNotice(null);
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

  const ocrBusy = Boolean(installingOcrLang || removingOcrLang || clearingOcr);

  const handleInstallOcrLanguage = async (langId: string, label: string) => {
    if (ocrBusy) return;
    setInstallingOcrLang(langId);
    setOcrProgress({
      lang: langId,
      stage: `Preparing ${label} OCR download…`,
      downloadedBytes: 0,
      totalBytes: null,
      percent: 2,
    });
    setNotice(null);
    try {
      const updated = await clairApi.installOcrLanguage(langId);
      setOcrStatus(updated);
      setNotice({
        kind: "ok",
        text: `${label} OCR pack installed and ready offline.`,
      });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    } finally {
      setInstallingOcrLang(null);
      setOcrProgress(null);
    }
  };

  const handleRemoveOcrLanguage = async (langId: string, label: string) => {
    if (ocrBusy) return;
    setRemovingOcrLang(langId);
    setNotice(null);
    try {
      const updated = await clairApi.removeOcrLanguage(langId);
      setOcrStatus(updated);
      setNotice({ kind: "ok", text: `Removed ${label} OCR pack.` });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    } finally {
      setRemovingOcrLang(null);
    }
  };

  const handleClearAllOcr = async () => {
    if (ocrBusy) return;
    setClearingOcr(true);
    setNotice(null);
    try {
      const result = await clairApi.clearOcrModels();
      setOcrStatus(result.status);
      setNotice({
        kind: "ok",
        text: result.runtimeLockedUntilRestart
          ? "Removed all OCR packs. Restart Clair to also remove the loaded OCR runtime."
          : "Removed all local OCR packs and runtime files.",
      });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    } finally {
      setClearingOcr(false);
    }
  };

  if (loading) {
    return (
      <div className="px-[40px] py-[28px] text-[12px] text-[var(--clair-text-muted)]">
        Loading extras…
      </div>
    );
  }

  const availableVoices = audioStatus?.piper.availableVoices ?? [];
  const installedCatalogVoices = availableVoices.filter((v) => v.installed);
  const selectedVoiceSpec = availableVoices.find((v) => v.lang === selectedVoiceLang);
  const piperActive = Boolean(
    audioStatus?.piper.binaryFound && audioStatus?.piper.voiceModelFound,
  );

  const availableOcrLanguages = ocrStatus?.availableLanguages ?? [];
  const installedOcrCount = ocrStatus?.installedLanguages.length ?? 0;
  const ocrEngineReady = Boolean(ocrStatus?.engineReady);
  const ocrActive = ocrEngineReady && installedOcrCount > 0;
  const ocrNeedsEngineOnly = !ocrEngineReady && installedOcrCount > 0;
  const ocrDiskLabel =
    ocrStatus && ocrStatus.installedBytes > 0 ? formatMegabytes(ocrStatus.installedBytes) : "0 MB";

  return (
    <div className="flex flex-col gap-[12px] px-[40px] pt-[2px] pb-[28px]">
      {/* Page Header */}
      <div className="flex items-center justify-between gap-[12px]">
        <h1 className="text-[22px] font-bold leading-[28px] tracking-[-0.4px] text-[var(--clair-text-primary)]">
          Extras
        </h1>
        {notice && (
          <span
            className={`max-w-[400px] shrink-0 truncate rounded-[6px] px-[10px] py-[4px] text-[11px] font-medium ${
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

      {/* 1. SCREEN OCR LANGUAGES */}
      <section className="flex flex-col gap-[10px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[18px] py-[13px]">
        <div className="flex flex-wrap items-center justify-between gap-[8px]">
          <div className="flex items-center gap-[6px]">
            <ScanText className="size-[13px] text-[var(--clair-text-brand)]" />
            <h2 className="text-[11px] font-semibold leading-[15px] tracking-[0.7px] text-[var(--clair-text-muted)] uppercase">
              SCREEN OCR LANGUAGES
            </h2>
          </div>
          <div className="flex items-center gap-[6px]">
            <span
              className={`rounded-[6px] px-[8px] py-[2px] text-[10px] font-medium leading-[14px] text-[var(--clair-text-primary)] ${
                ocrActive
                  ? "bg-[var(--clair-bg-emerald-soft)]"
                  : "bg-[var(--clair-bg-saffron-soft)]"
              }`}
            >
              {ocrActive
                ? `${installedOcrCount} ${installedOcrCount === 1 ? "pack" : "packs"} ready · ${ocrDiskLabel}`
                : ocrNeedsEngineOnly
                  ? `Runtime needed · ${ocrDiskLabel}`
                  : "Not installed · 0 MB"}
            </span>
            {ocrStatus && ocrStatus.installedBytes > 0 && (
              <button
                type="button"
                disabled={ocrBusy}
                onClick={() => void handleClearAllOcr()}
                title="Remove all downloaded OCR language packs and runtime files"
                className="rounded-[6px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[8px] py-[2px] text-[10px] font-medium leading-[14px] text-[var(--clair-text-secondary)] transition-colors hover:border-[var(--clair-border-rose)] hover:text-[var(--clair-text-rose)] disabled:opacity-45"
              >
                {clearingOcr ? "Removing…" : "Remove all"}
              </button>
            )}
          </div>
        </div>

        {/* Recovery action if packs exist on disk without the shared runtime/detector */}
        {ocrNeedsEngineOnly && availableOcrLanguages.length > 0 && (
          <div className="flex items-center justify-between gap-[10px] rounded-[10px] border border-[var(--clair-border-saffron)] bg-[var(--clair-bg-saffron-soft)] px-[12px] py-[8px]">
            <span className="text-[11px] font-medium text-[var(--clair-text-saffron)]">
              OCR runtime (~12 MB) required
            </span>
            <button
              type="button"
              disabled={ocrBusy}
              onClick={() => {
                const first =
                  availableOcrLanguages.find((l) => l.installed) ?? availableOcrLanguages[0];
                if (first) {
                  void handleInstallOcrLanguage(first.id, first.label);
                }
              }}
              className="inline-flex shrink-0 items-center gap-[5px] rounded-[8px] bg-[var(--clair-bg-brand-solid)] px-[10px] py-[5px] text-[11px] font-semibold text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)] disabled:opacity-50"
            >
              <Download className="size-[12px]" />
              Install runtime
            </button>
          </div>
        )}

        {/* Live OCR Download Progress Bar */}
        {installingOcrLang && ocrProgress && (
          <div className="flex flex-col gap-[4px] rounded-[10px] border border-[var(--clair-border-brand)] bg-[var(--clair-bg-brand-soft)]/55 px-[12px] py-[8px]">
            <div className="flex items-center justify-between text-[10px] font-medium leading-[14px] text-[var(--clair-text-secondary)]">
              <span>{ocrProgress.stage}</span>
              <span className="tabular-nums">
                {ocrProgress.totalBytes
                  ? `${formatMegabytes(ocrProgress.downloadedBytes)} / ${formatMegabytes(ocrProgress.totalBytes)} · `
                  : ""}
                {ocrProgress.percent}%
              </span>
            </div>
            <div className="h-[6px] w-full overflow-hidden rounded-full bg-[var(--clair-bg-subtle)]">
              <div
                className="h-full rounded-full bg-[var(--clair-bg-brand-solid)] transition-[width] duration-150"
                style={{ width: `${Math.max(4, ocrProgress.percent)}%` }}
              />
            </div>
          </div>
        )}

        {/* Compact Per-Script OCR Language List */}
        <div className="divide-y divide-[var(--clair-border-subtle)] overflow-hidden rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-canvas)]/45">
          {availableOcrLanguages.map((pack) => {
            const isInstallingThis = installingOcrLang === pack.id;
            const isRemovingThis = removingOcrLang === pack.id;
            return (
              <div
                key={pack.id}
                className="flex items-center justify-between gap-[12px] px-[12px] py-[8px]"
              >
                <div className="flex min-w-0 flex-wrap items-center gap-[6px]">
                  <span className="text-[12.5px] font-semibold leading-[17px] text-[var(--clair-text-primary)]">
                    {pack.label}
                  </span>
                  <span className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
                    ~{pack.sizeMb} MB
                  </span>
                  {pack.installed && (
                    <span className="inline-flex items-center gap-[3px] rounded-[5px] bg-[var(--clair-bg-emerald-soft)] px-[6px] py-[1px] text-[10px] font-medium leading-[14px] text-[var(--clair-text-emerald)]">
                      <Check className="size-[10px]" />
                      Installed
                    </span>
                  )}
                </div>

                {pack.installed ? (
                  <button
                    type="button"
                    disabled={ocrBusy}
                    onClick={() => void handleRemoveOcrLanguage(pack.id, pack.label)}
                    className="inline-flex h-[28px] shrink-0 items-center gap-[5px] rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[10px] text-[11px] font-semibold leading-[14px] text-[var(--clair-text-secondary)] transition-colors hover:border-[var(--clair-border-rose)] hover:text-[var(--clair-text-rose)] disabled:opacity-50"
                  >
                    {isRemovingThis ? (
                      <Loader2 className="size-[12px] animate-spin" />
                    ) : (
                      <Trash2 className="size-[12px]" />
                    )}
                    {isRemovingThis ? "Removing…" : "Remove"}
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={ocrBusy}
                    onClick={() => void handleInstallOcrLanguage(pack.id, pack.label)}
                    className="inline-flex h-[28px] shrink-0 items-center gap-[5px] rounded-[8px] bg-[var(--clair-bg-brand-solid)] px-[11px] text-[11px] font-semibold leading-[14px] text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)] disabled:opacity-55"
                  >
                    {isInstallingThis ? (
                      <Loader2 className="size-[12px] animate-spin" />
                    ) : (
                      <Download className="size-[12px]" />
                    )}
                    {isInstallingThis ? "Installing…" : "Download"}
                  </button>
                )}
              </div>
            );
          })}
        </div>
      </section>

      {/* 2. HUMAN PRONUNCIATION & OFFLINE VOICE */}
      <section className="flex flex-col gap-[10px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[18px] py-[13px]">
        <div className="flex flex-wrap items-center justify-between gap-[8px]">
          <div className="flex items-center gap-[6px]">
            <Volume2 className="size-[13px] text-[var(--clair-text-brand)]" />
            <h2 className="text-[11px] font-semibold leading-[15px] tracking-[0.7px] text-[var(--clair-text-muted)] uppercase">
              HUMAN PRONUNCIATION &amp; OFFLINE VOICE
            </h2>
          </div>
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
              <span className="tabular-nums">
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
    </div>
  );
}
