import { useState } from "react";
import { Loader2, Volume2 } from "lucide-react";

import { pronunciation, type PlaybackResult } from "../lib/pronunciation";
import type { Register } from "../types/clair";

const REGISTER_STYLES: Record<Register, string> = {
  formal:
    "bg-indigo-100 text-indigo-800 border-indigo-200 dark:bg-indigo-950/80 dark:text-indigo-200 dark:border-indigo-800",
  neutral:
    "bg-slate-100 text-slate-700 border-slate-200 dark:bg-slate-800 dark:text-slate-300 dark:border-slate-700",
  casual:
    "bg-amber-100 text-amber-800 border-amber-200 dark:bg-amber-950/70 dark:text-amber-200 dark:border-amber-800",
  slang:
    "bg-rose-100 text-rose-800 border-rose-200 dark:bg-rose-950/70 dark:text-rose-200 dark:border-rose-800",
};

export function RegisterBadge({ register }: { register: Register }) {
  return (
    <span
      className={`inline-flex items-center rounded-full border px-2 py-0.5 text-[11px] font-medium capitalize tracking-wide ${REGISTER_STYLES[register]}`}
    >
      {register}
    </span>
  );
}

export function SpeakButton({
  text,
  lang,
  compact = false,
}: {
  text: string;
  lang: string;
  compact?: boolean;
}) {
  const [state, setState] = useState<"idle" | "loading" | "playing">("idle");
  const [lastPlayback, setLastPlayback] = useState<PlaybackResult | null>(null);

  if (!pronunciation.isSupported()) {
    return null;
  }

  const handleClick = async () => {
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

  const badgeLabel =
    lastPlayback?.origin === "wikimedia_human"
      ? "Human"
      : lastPlayback?.origin === "piper_neural"
        ? "Neural"
        : null;

  const tooltip = lastPlayback
    ? `${lastPlayback.attribution}${lastPlayback.fromCache ? " (cached)" : ""}`
    : "Listen (native human recording → local neural → system voice)";

  return (
    <button
      type="button"
      onClick={() => void handleClick()}
      title={tooltip}
      className={`inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white text-slate-600 transition hover:border-indigo-300 hover:text-indigo-700 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300 dark:hover:border-indigo-500 dark:hover:text-indigo-300 ${
        compact ? "px-1.5 py-1 text-[10px]" : "px-2 py-1 text-xs font-medium"
      } ${state !== "idle" ? "border-indigo-400 text-indigo-600 dark:text-indigo-300" : ""}`}
    >
      {state === "loading" ? (
        <Loader2 className="h-3.5 w-3.5 animate-spin" />
      ) : (
        <Volume2 className="h-3.5 w-3.5" />
      )}
      {!compact && <span>{state !== "idle" ? "Playing…" : "Listen"}</span>}
      {badgeLabel && (
        <span className="rounded bg-emerald-100 px-1 py-0.2 text-[9px] font-semibold text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300">
          {badgeLabel}
        </span>
      )}
    </button>
  );
}
