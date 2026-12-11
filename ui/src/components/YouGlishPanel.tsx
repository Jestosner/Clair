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
  compact = false,
}: {
  phrase: string;
  lang: string;
  compact?: boolean;
}) {
  const [opening, setOpening] = useState(false);

  const handleOpen = async () => {
    setOpening(true);
    try {
      await clairApi.openRealClips(phrase, lang);
    } finally {
      setOpening(false);
    }
  };

  return (
    <button
      type="button"
      onClick={() => void handleOpen()}
      disabled={opening}
      title="Open real native-speaker YouTube clips on YouGlish in Clair's clips viewer"
      className={`inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white text-slate-600 transition hover:border-indigo-300 hover:text-indigo-700 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300 dark:hover:border-indigo-500 dark:hover:text-indigo-300 ${
        compact ? "px-1.5 py-1 text-[10px] font-medium" : "px-2 py-1 text-xs font-medium"
      }`}
    >
      {opening ? (
        <Loader2 className="h-3.5 w-3.5 animate-spin" />
      ) : (
        <Film className="h-3.5 w-3.5" />
      )}
      <span>Real Clips</span>
    </button>
  );
}
