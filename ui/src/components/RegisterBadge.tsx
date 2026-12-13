import { useState } from "react";
import { Loader2, Volume2 } from "lucide-react";

import { pronunciation, type PlaybackResult } from "../lib/pronunciation";
import type { Register } from "../types/clair";

const REGISTER_STYLES: Record<Register, string> = {
  formal: "bg-[var(--clair-bg-brand-soft)] text-[var(--clair-text-primary)]",
  neutral: "bg-[var(--clair-bg-subtle)] text-[var(--clair-text-primary)]",
  casual: "bg-[var(--clair-bg-saffron-soft)] text-[var(--clair-text-primary)]",
  slang: "bg-[var(--clair-bg-rose-soft)] text-[var(--clair-text-primary)]",
};

export function RegisterBadge({ register }: { register: Register }) {
  return (
    <span
      className={`inline-flex shrink-0 items-center rounded-full px-[8px] py-[2px] text-[11px] font-semibold leading-[14px] capitalize tracking-[0.2px] ${REGISTER_STYLES[register]}`}
    >
      {register}
    </span>
  );
}

export function SpeakButton({
  text,
  lang,
  size = "md",
}: {
  text: string;
  lang: string;
  size?: "sm" | "md" | "lg";
}) {
  const [state, setState] = useState<"idle" | "loading" | "playing">("idle");
  const [lastPlayback, setLastPlayback] = useState<PlaybackResult | null>(null);

  if (!pronunciation.isSupported()) {
    return null;
  }

  const handleClick = async (event: React.MouseEvent) => {
    event.stopPropagation();
    if (state !== "idle") {
      pronunciation.stop();
      setState("idle");
      return;
    }
    setState("loading");
    try {
      const result = await pronunciation.speak(text, lang, (resolved) => {
        setLastPlayback(resolved);
        setState("playing");
      });
      if (result) {
        setLastPlayback(result);
      }
    } finally {
      setState("idle");
    }
  };

  const tooltip = lastPlayback
    ? `${lastPlayback.attribution}${lastPlayback.fromCache ? " (cached)" : ""}`
    : "Listen (native human recording → local neural → system voice)";

  const dimClass =
    size === "lg" ? "size-[30px]" : size === "sm" ? "size-[26px]" : "size-[28px]";

  return (
    <button
      type="button"
      onClick={(e) => void handleClick(e)}
      title={tooltip}
      aria-label="Play pronunciation"
      className={`inline-flex shrink-0 items-center justify-center rounded-[8px] transition-colors ${dimClass} ${
        state !== "idle"
          ? "bg-[var(--clair-bg-brand-soft)] text-[var(--clair-text-brand)]"
          : "bg-[var(--clair-bg-subtle)] text-[var(--clair-text-secondary)] hover:bg-[var(--clair-bg-subtle-hover)] hover:text-[var(--clair-text-primary)]"
      }`}
    >
      {state === "loading" ? (
        <Loader2 className="size-[14px] animate-spin" />
      ) : (
        <Volume2 className="size-[14px]" />
      )}
    </button>
  );
}
