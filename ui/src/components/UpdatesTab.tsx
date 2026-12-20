import { useCallback, useEffect, useRef, useState } from "react";
import { AlertCircle, CheckCircle2, Download, Loader2, RefreshCw } from "lucide-react";

import { clairApi, parseCommandError } from "../lib/api";
import type { UpdateStatus } from "../types/clair";

function formatReleaseDate(raw?: string | null): string | null {
  if (!raw) return null;
  const parsed = new Date(raw);
  if (Number.isNaN(parsed.getTime())) return null;
  return `Released ${parsed.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
  })}`;
}

function formatLastChecked(raw?: string | null): string {
  if (!raw) return "Not checked yet";
  const parsed = new Date(raw);
  if (Number.isNaN(parsed.getTime())) return "Not checked yet";

  const now = new Date();
  const isToday =
    parsed.getFullYear() === now.getFullYear() &&
    parsed.getMonth() === now.getMonth() &&
    parsed.getDate() === now.getDate();

  const time = parsed.toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });

  if (isToday) {
    return `Last checked today at ${time}`;
  }

  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  const isYesterday =
    parsed.getFullYear() === yesterday.getFullYear() &&
    parsed.getMonth() === yesterday.getMonth() &&
    parsed.getDate() === yesterday.getDate();

  if (isYesterday) {
    return `Last checked yesterday at ${time}`;
  }

  const date = parsed.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
  });
  return `Last checked ${date} at ${time}`;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(0)} KB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/** Extracts clean single-line highlights from Markdown GitHub Release notes. */
function parseReleaseNotes(raw?: string | null): string[] {
  if (!raw) return [];

  const lines = raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && !line.startsWith("#"));

  const bullets: string[] = [];
  for (const line of lines) {
    if (/^[-*•]\s+/.test(line)) {
      const cleaned = line
        .replace(/^[-*•]\s+/, "")
        .replace(/\*\*(.*?)\*\*/g, "$1")
        .replace(/`([^`]+)`/g, "$1")
        .trim();
      if (cleaned) bullets.push(cleaned);
    }
  }

  if (bullets.length > 0) {
    return bullets.slice(0, 8);
  }

  return lines
    .map((line) =>
      line
        .replace(/\*\*(.*?)\*\*/g, "$1")
        .replace(/`([^`]+)`/g, "$1")
        .trim(),
    )
    .filter(Boolean)
    .slice(0, 5);
}

export function UpdatesTab({
  updateStatus,
  onUpdateStatusChange,
}: {
  updateStatus: UpdateStatus;
  onUpdateStatusChange: (status: UpdateStatus) => void;
}) {
  const [appVersion, setAppVersion] = useState<string>("");
  const [cachedAvailable, setCachedAvailable] = useState<{
    version: string;
    notes: string | null;
    pubDate: string | null;
    downloadUrl: string | null;
  } | null>(null);
  const [lastCheckedAt, setLastCheckedAt] = useState<string | null>(null);
  const autoCheckedRef = useRef(false);

  const handleCheck = useCallback(
    async (installIfFound: boolean) => {
      onUpdateStatusChange({ status: "checking" });
      try {
        const next = await clairApi.checkForUpdate(installIfFound);
        onUpdateStatusChange(next);
      } catch (err) {
        const msg = parseCommandError(err).message;
        onUpdateStatusChange({
          status: "error",
          message: msg,
          lastCheckedAt: new Date().toISOString(),
        });
      }
    },
    [onUpdateStatusChange],
  );

  useEffect(() => {
    void clairApi
      .getAppVersion()
      .then(setAppVersion)
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!autoCheckedRef.current && updateStatus.status === "idle") {
      autoCheckedRef.current = true;
      void handleCheck(false);
    }
  }, [updateStatus.status, handleCheck]);

  useEffect(() => {
    if ("lastCheckedAt" in updateStatus && updateStatus.lastCheckedAt) {
      setLastCheckedAt(updateStatus.lastCheckedAt);
    }
    if (updateStatus.status === "available") {
      setCachedAvailable({
        version: updateStatus.version,
        notes: updateStatus.notes,
        pubDate: updateStatus.pubDate ?? null,
        downloadUrl: updateStatus.downloadUrl ?? null,
      });
    } else if (updateStatus.status === "upToDate") {
      setCachedAvailable(null);
    }
  }, [updateStatus]);

  const currentVersion =
    ("currentVersion" in updateStatus && updateStatus.currentVersion) || appVersion || "—";
  const versionBadge = currentVersion !== "—" ? `v${currentVersion}` : "";

  const isAvailableFlow =
    updateStatus.status === "available" ||
    updateStatus.status === "downloading" ||
    updateStatus.status === "installing";

  const isChecking = updateStatus.status === "checking";
  const isDownloading = updateStatus.status === "downloading";
  const isInstalling = updateStatus.status === "installing";
  const isBusy = isChecking || isDownloading || isInstalling;

  const targetVersion =
    updateStatus.status === "available" ||
    updateStatus.status === "downloading" ||
    updateStatus.status === "installing"
      ? updateStatus.version
      : (cachedAvailable?.version ?? "");

  const notes =
    updateStatus.status === "available"
      ? updateStatus.notes
      : (cachedAvailable?.notes ?? null);
  const releaseNotes = parseReleaseNotes(notes);
  const pubDate =
    updateStatus.status === "available"
      ? updateStatus.pubDate
      : (cachedAvailable?.pubDate ?? null);
  const downloadUrl =
    updateStatus.status === "available"
      ? (updateStatus.downloadUrl ?? null)
      : (cachedAvailable?.downloadUrl ?? null);
  const releaseDateLabel = formatReleaseDate(pubDate);

  return (
    <div className="flex flex-col gap-[20px] px-[40px] pt-[6px] pb-[28px]">
      {/* Page Header (Figma MainHeader) */}
      <div className="flex items-center justify-between">
        <h1 className="text-[22px] font-bold leading-[28px] tracking-[-0.4px] text-[var(--clair-text-primary)]">
          Updates
        </h1>
        {versionBadge && (
          <span className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
            {versionBadge}
          </span>
        )}
      </div>

      {isAvailableFlow ? (
        <>
          {/* STATE A: Update Available / Downloading / Installing (Figma App / 09) */}
          <section className="flex flex-col gap-[18px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[26px] py-[24px] shadow-[var(--clair-shadow-card)]">
            {/* Top Status Pill + Release Date */}
            <div className="flex items-center justify-between gap-[12px]">
              <span className="inline-flex items-center gap-[6px] rounded-full border border-[var(--clair-border-saffron)] bg-[var(--clair-bg-saffron-soft)] px-[10px] py-[4px]">
                <span
                  aria-hidden="true"
                  className="size-[6px] shrink-0 rounded-full bg-[var(--clair-bg-saffron-solid)]"
                />
                <span className="text-[11px] font-semibold leading-[14px] tracking-[0.2px] text-[var(--clair-text-saffron)]">
                  {isDownloading
                    ? "Downloading update"
                    : isInstalling
                      ? "Installing update"
                      : "Update available"}
                </span>
              </span>

              {releaseDateLabel && (
                <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
                  {releaseDateLabel}
                </span>
              )}
            </div>

            {/* Display Title Block */}
            <div className="flex flex-col gap-[4px]">
              <h2 className="font-display text-[26px] font-bold leading-[32px] tracking-[0.3px] text-[var(--clair-text-primary)]">
                Clair v{targetVersion}
              </h2>
              <p className="text-[13px] font-normal leading-[20px] text-[var(--clair-text-secondary)]">
                {isDownloading
                  ? "Downloading verified update package in the background."
                  : isInstalling
                    ? "Installing verified update and relaunching Clair…"
                    : "A new version of Clair is ready to download and install."}
              </p>
            </div>

            {/* Version Comparison Well */}
            <div className="flex items-center justify-between rounded-[12px] border border-[var(--clair-border-subtle)] bg-[var(--clair-bg-subtle)] px-[18px] py-[14px]">
              <div className="flex flex-col items-start gap-[2px] font-medium">
                <span className="text-[10px] leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
                  Current version
                </span>
                <span className="text-[14px] leading-[21px] text-[var(--clair-text-primary)]">
                  {versionBadge || "—"}
                </span>
              </div>

              <span
                aria-hidden="true"
                className="text-[13px] font-normal leading-[20px] text-[var(--clair-text-muted)]"
              >
                →
              </span>

              <div className="flex flex-col items-end gap-[2px] font-medium">
                <span className="text-[10px] leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
                  New version
                </span>
                <span className="text-[14px] leading-[21px] text-[var(--clair-text-brand)]">
                  v{targetVersion}
                </span>
              </div>
            </div>

            {/* Release Notes */}
            {releaseNotes.length > 0 && (
              <div className="flex flex-col gap-[6px]">
                <h3 className="text-[11px] font-semibold leading-[15px] tracking-[0.7px] text-[var(--clair-text-muted)] uppercase">
                  WHAT&apos;S NEW
                </h3>
                <ul className="flex flex-col gap-[4px]">
                  {releaseNotes.map((item, idx) => (
                    <li
                      key={idx}
                      className="text-[12px] font-normal leading-[18px] text-[var(--clair-text-secondary)]"
                    >
                      • {item}
                    </li>
                  ))}
                </ul>
              </div>
            )}

            {/* Live Download / Install Progress */}
            {(isDownloading || isInstalling) && (
              <div className="flex flex-col gap-[6px]">
                <div className="flex items-center justify-between text-[11px] font-medium text-[var(--clair-text-secondary)]">
                  <span>
                    {updateStatus.status === "downloading"
                      ? `Downloading Clair v${updateStatus.version}…`
                      : `Installing Clair v${targetVersion}…`}
                  </span>
                  <span className="tabular-nums text-[var(--clair-text-brand)]">
                    {updateStatus.status === "downloading"
                      ? updateStatus.totalBytes
                        ? `${formatBytes(updateStatus.downloadedBytes)} / ${formatBytes(updateStatus.totalBytes)} · ${updateStatus.percent}%`
                        : `${updateStatus.percent}%`
                      : "Relaunching"}
                  </span>
                </div>
                <div className="h-[6px] w-full overflow-hidden rounded-full bg-[var(--clair-bg-subtle)]">
                  <div
                    className="h-full rounded-full bg-[var(--clair-bg-brand-solid)] transition-[width] duration-200"
                    style={{
                      width: `${
                        updateStatus.status === "downloading"
                          ? Math.max(4, updateStatus.percent)
                          : 100
                      }%`,
                    }}
                  />
                </div>
              </div>
            )}

            {/* Actions Row */}
            <div className="flex items-center gap-[10px] pt-[4px]">
              <button
                type="button"
                disabled={isBusy}
                onClick={() =>
                  downloadUrl
                    ? void clairApi.openExternalUrl(downloadUrl)
                    : void handleCheck(true)
                }
                className="inline-flex items-center justify-center gap-[6px] rounded-[12px] bg-[var(--clair-bg-brand-solid)] px-[16px] py-[8px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)] disabled:opacity-50"
              >
                {isDownloading || isInstalling ? (
                  <Loader2 className="size-[15px] shrink-0 animate-spin" />
                ) : (
                  <Download className="size-[15px] shrink-0" />
                )}
                {isDownloading
                  ? `Downloading ${updateStatus.percent}%…`
                  : isInstalling
                    ? "Installing…"
                    : downloadUrl
                      ? `Download v${targetVersion} ↗`
                      : `Update to v${targetVersion}`}
              </button>

              <button
                type="button"
                disabled={isBusy}
                onClick={() => void handleCheck(false)}
                className="inline-flex items-center justify-center gap-[6px] rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[16px] py-[8px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-primary)] transition-colors hover:bg-[var(--clair-bg-subtle)] disabled:opacity-50"
              >
                <RefreshCw className="size-[15px] shrink-0" />
                Check again
              </button>
            </div>
          </section>

          {/* Bottom Version Footer Card (Figma VersionFooter) */}
          <div className="flex items-center justify-between rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[18px] py-[12px]">
            <p className="text-[12px] font-normal leading-[18px] text-[var(--clair-text-muted)]">
              Current version: {versionBadge || "—"} · Windows x64
            </p>
          </div>
        </>
      ) : (
        /* STATE B: Up to Date / Checking / Error (Figma App / 10) */
        <section className="flex flex-col items-center justify-center gap-[14px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[36px] py-[48px] text-center shadow-[var(--clair-shadow-card)]">
          {/* Status Icon Badge */}
          {updateStatus.status === "error" ? (
            <div className="flex size-[52px] shrink-0 items-center justify-center rounded-full border border-[var(--clair-border-rose)] bg-[var(--clair-bg-rose-soft)] text-[var(--clair-text-rose)]">
              <AlertCircle className="size-[24px]" />
            </div>
          ) : isChecking ? (
            <div className="flex size-[52px] shrink-0 items-center justify-center rounded-full border border-[var(--clair-border-brand)] bg-[var(--clair-bg-brand-soft)] text-[var(--clair-text-brand)]">
              <RefreshCw className="size-[22px] animate-spin" />
            </div>
          ) : (
            <div className="flex size-[52px] shrink-0 items-center justify-center rounded-full border border-[var(--clair-border-emerald)] bg-[var(--clair-bg-emerald-soft)]/35 text-[var(--clair-text-emerald)]">
              <CheckCircle2 className="size-[24px]" />
            </div>
          )}

          {/* Display Title */}
          <h2 className="font-display text-[26px] font-bold leading-[32px] tracking-[0.3px] text-[var(--clair-text-primary)]">
            {updateStatus.status === "error"
              ? "Update check failed"
              : isChecking
                ? "Checking for updates"
                : "You’re up to date"}
          </h2>

          {/* Subtitle */}
          <p className="max-w-[440px] text-[13px] font-normal leading-[20px] text-[var(--clair-text-secondary)]">
            {updateStatus.status === "error"
              ? updateStatus.message
              : isChecking
                ? "Checking GitHub Releases for the latest signed Clair build…"
                : "Clair is running the latest version available."}
          </p>

          {/* Current Version Pill */}
          <div className="inline-flex items-center gap-[8px] rounded-full border border-[var(--clair-border-default)] bg-[var(--clair-bg-subtle)] px-[14px] py-[6px] text-[12px]">
            <span className="font-normal leading-[18px] text-[var(--clair-text-muted)]">
              Current version
            </span>
            <span className="font-semibold leading-[16px] text-[var(--clair-text-primary)]">
              {versionBadge || "—"}
            </span>
          </div>

          {/* Check for Updates Button */}
          <div className="pt-[6px]">
            <button
              type="button"
              disabled={isChecking}
              onClick={() => void handleCheck(false)}
              className="inline-flex items-center justify-center gap-[6px] rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[16px] py-[8px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-primary)] transition-colors hover:bg-[var(--clair-bg-subtle)] disabled:opacity-50"
            >
              <RefreshCw
                className={`size-[15px] shrink-0 ${isChecking ? "animate-spin" : ""}`}
              />
              {isChecking
                ? "Checking…"
                : updateStatus.status === "error"
                  ? "Try again"
                  : "Check for updates"}
            </button>
          </div>

          {/* Last Checked Timestamp */}
          <p className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
            {formatLastChecked(lastCheckedAt)}
          </p>
        </section>
      )}
    </div>
  );
}
