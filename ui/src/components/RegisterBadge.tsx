import { useState } from "react";
import { Volume2 } from "lucide-react";

import { pronunciation } from "../lib/pronunciation";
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
  const [speaking, setSpeaking] = useState(false);

  if (!pronunciation.isSupported()) {
    return null;
  }

  const handleClick = async () => {
    if (speaking) {
      pronunciation.stop();
      setSpeaking(false);
      return;
    }
    setSpeaking(true);
    try {
      await pronunciation.speak(text, lang);
    } finally {
      setSpeaking(false);
    }
  };

  return (
    <button
      type="button"
      onClick={handleClick}
      title="Listen to pronunciation"
      className={`inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white text-slate-600 transition hover:border-indigo-300 hover:text-indigo-700 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300 dark:hover:border-indigo-500 dark:hover:text-indigo-300 ${
        compact ? "p-1" : "px-2 py-1 text-xs font-medium"
      } ${speaking ? "border-indigo-400 text-indigo-600 dark:text-indigo-300" : ""}`}
    >
      <Volume2 className={compact ? "h-3.5 w-3.5" : "h-3.5 w-3.5"} />
      {!compact && <span>{speaking ? "Speaking…" : "Listen"}</span>}
    </button>
  );
}
