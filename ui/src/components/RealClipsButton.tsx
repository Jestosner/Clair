import { useState } from "react";
import { Film, Loader2 } from "lucide-react";

import { clairApi } from "../lib/api";

/**
 * Opens Clair's dedicated first-party native WebView2 window directly on YouGlish
 * so real native-speaker YouTube clips play cleanly without iframe/CORS/embed failures.
 */
export function RealClipsButton({
  phrase,
  lang,
  size = "md",
  tone = "subtle",
  returnTo = "main",
}: {
  phrase: string;
  lang: string;
  size?: "sm" | "md" | "lg";
  tone?: "subtle" | "brand";
  returnTo?: "popup" | "main";
}) {
  const [opening, setOpening] = useState(false);

  const handleOpen = async (event: React.MouseEvent) => {
    event.stopPropagation();
    setOpening(true);
    try {
      await clairApi.openRealClips(phrase, lang, returnTo);
    } finally {
      setOpening(false);
    }
  };

  const dimClass =
    size === "lg" ? "size-[30px]" : size === "sm" ? "size-[26px]" : "size-[28px]";

  const toneClass =
    tone === "brand"
      ? "bg-[var(--clair-bg-brand-soft)] text-[var(--clair-text-brand)] hover:bg-[var(--clair-bg-brand-soft-hover)]"
      : "bg-[var(--clair-bg-subtle)] text-[var(--clair-text-secondary)] hover:bg-[var(--clair-bg-subtle-hover)] hover:text-[var(--clair-text-primary)]";

  return (
    <button
      type="button"
      onClick={(e) => void handleOpen(e)}
      disabled={opening}
      title="Watch real native-speaker clips on YouGlish"
      aria-label="Watch real native-speaker clips"
      className={`inline-flex shrink-0 items-center justify-center rounded-[8px] transition-colors disabled:opacity-50 ${dimClass} ${toneClass}`}
    >
      {opening ? (
        <Loader2 className="size-[14px] animate-spin" />
      ) : (
        <Film className="size-[14px]" />
      )}
    </button>
  );
}
