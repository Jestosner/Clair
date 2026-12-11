import { useEffect, useId, useRef, useState } from "react";
import { ExternalLink, Film, X } from "lucide-react";

import { clairApi } from "../lib/api";

declare global {
  interface Window {
    YG?: {
      Widget: new (
        id: string,
        opts: {
          width?: number;
          components?: number;
          events?: {
            onFetchDone?: (e: { totalResult: number }) => void;
            onError?: () => void;
          };
        },
      ) => {
        fetch: (query: string, lang: string) => void;
        pause?: () => void;
      };
    };
    onYouglishAPIReady?: () => void;
  }
}

const YOUGLISH_LANG_MAP: Record<string, string> = {
  fr: "french",
  en: "english",
  es: "spanish",
  de: "german",
  it: "italian",
  pt: "portuguese",
  ar: "arabic",
  ja: "japanese",
  ko: "korean",
  zh: "chinese",
};

let youglishLoaderPromise: Promise<void> | null = null;

function ensureYouGlishScript(): Promise<void> {
  if (typeof window === "undefined") {
    return Promise.reject(new Error("no window"));
  }
  if (window.YG?.Widget) {
    return Promise.resolve();
  }
  if (youglishLoaderPromise) {
    return youglishLoaderPromise;
  }

  youglishLoaderPromise = new Promise((resolve, reject) => {
    const prevReady = window.onYouglishAPIReady;
    window.onYouglishAPIReady = () => {
      prevReady?.();
      resolve();
    };

    const existing = document.querySelector<HTMLScriptElement>(
      'script[src="https://youglish.com/public/emb/widget.js"]',
    );
    if (existing) {
      return;
    }

    const script = document.createElement("script");
    script.src = "https://youglish.com/public/emb/widget.js";
    script.async = true;
    script.charset = "utf-8";
    script.onerror = () => {
      youglishLoaderPromise = null;
      reject(new Error("Failed to load YouGlish widget script"));
    };
    document.head.appendChild(script);
  });

  return youglishLoaderPromise;
}

export function buildYouGlishUrl(phrase: string, langCode: string): string {
  const ygLang = YOUGLISH_LANG_MAP[langCode.toLowerCase()] ?? "french";
  const cleaned = phrase.trim().replace(/[«»"“”!?.,;:]+$/g, "");
  return `https://youglish.com/pronounce/${encodeURIComponent(cleaned)}/${ygLang}`;
}

export function RealClipsButton({
  phrase,
  lang,
  compact = false,
}: {
  phrase: string;
  lang: string;
  compact?: boolean;
}) {
  const [open, setOpen] = useState(false);

  return (
    <>
      <button
        type="button"
        onClick={() => setOpen((prev) => !prev)}
        title="Hear real native speakers say this in YouTube clips (YouGlish)"
        className={`inline-flex items-center gap-1 rounded-md border transition ${
          open
            ? "border-indigo-400 bg-indigo-50 text-indigo-700 dark:border-indigo-500 dark:bg-indigo-950/70 dark:text-indigo-300"
            : "border-slate-200 bg-white text-slate-600 hover:border-indigo-300 hover:text-indigo-700 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300 dark:hover:border-indigo-500"
        } ${compact ? "px-1.5 py-1 text-[10px] font-medium" : "px-2 py-1 text-xs font-medium"}`}
      >
        <Film className="h-3.5 w-3.5" />
        <span>Real Clips</span>
      </button>

      {open && (
        <div className="w-full basis-full pt-2">
          <YouGlishPanel phrase={phrase} lang={lang} onClose={() => setOpen(false)} />
        </div>
      )}
    </>
  );
}

export function YouGlishPanel({
  phrase,
  lang,
  onClose,
}: {
  phrase: string;
  lang: string;
  onClose: () => void;
}) {
  const rawId = useId();
  const containerId = `yg-${rawId.replace(/[^a-zA-Z0-9_-]/g, "")}`;
  const [status, setStatus] = useState<"loading" | "ready" | "empty" | "error">("loading");
  const [trackCount, setTrackCount] = useState<number | null>(null);
  const widgetRef = useRef<{ pause?: () => void } | null>(null);

  const ygLang = YOUGLISH_LANG_MAP[lang.toLowerCase()] ?? "french";
  const externalUrl = buildYouGlishUrl(phrase, lang);

  useEffect(() => {
    let cancelled = false;
    setStatus("loading");
    setTrackCount(null);

    ensureYouGlishScript()
      .then(() => {
        if (cancelled || !window.YG?.Widget) return;
        const widget = new window.YG.Widget(containerId, {
          width: 360,
          components: 248, // video + captions + controls
          events: {
            onFetchDone: (e) => {
              if (cancelled) return;
              setTrackCount(e.totalResult);
              setStatus(e.totalResult > 0 ? "ready" : "empty");
            },
            onError: () => {
              if (!cancelled) setStatus("error");
            },
          },
        });
        widgetRef.current = widget;
        const cleaned = phrase.trim().replace(/[«»"“”!?.,;:]+$/g, "");
        widget.fetch(cleaned, ygLang);
      })
      .catch(() => {
        if (!cancelled) setStatus("error");
      });

    return () => {
      cancelled = true;
      widgetRef.current?.pause?.();
      widgetRef.current = null;
    };
  }, [containerId, phrase, ygLang]);

  return (
    <div className="overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xs dark:border-slate-700 dark:bg-slate-900">
      <div className="flex items-center justify-between border-b border-slate-100 px-3 py-1.5 text-[11px] dark:border-slate-800">
        <div className="flex items-center gap-1.5 font-semibold text-slate-700 dark:text-slate-200">
          <Film className="h-3.5 w-3.5 text-indigo-500" />
          <span>Native Video Clips (YouGlish)</span>
          {trackCount !== null && trackCount > 0 && (
            <span className="rounded bg-indigo-50 px-1.5 py-0.5 text-[10px] font-medium text-indigo-700 dark:bg-indigo-950 dark:text-indigo-300">
              {trackCount.toLocaleString()} clips
            </span>
          )}
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => void clairApi.openExternalUrl(externalUrl)}
            title="Open on YouGlish in your browser"
            className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-medium text-indigo-600 hover:bg-indigo-50 dark:text-indigo-400 dark:hover:bg-indigo-950/60"
          >
            <ExternalLink className="h-3 w-3" />
            Browser
          </button>
          <button
            type="button"
            onClick={onClose}
            className="rounded p-0.5 text-slate-400 hover:bg-slate-100 hover:text-slate-600 dark:hover:bg-slate-800"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      <div className="p-2">
        {status === "loading" && (
          <p className="py-4 text-center text-xs text-slate-400">
            Finding real {ygLang} speakers saying “{phrase}”…
          </p>
        )}
        {status === "empty" && (
          <p className="py-3 text-center text-xs text-slate-500 dark:text-slate-400">
            No exact video clips matched this full phrase — try opening a shorter idiom in your
            browser.
          </p>
        )}
        {status === "error" && (
          <div className="space-y-2 py-3 text-center text-xs text-slate-500 dark:text-slate-400">
            <p>Embedded video clip player couldn&apos;t load right now.</p>
            <button
              type="button"
              onClick={() => void clairApi.openExternalUrl(externalUrl)}
              className="rounded-lg bg-indigo-600 px-3 py-1 font-semibold text-white hover:bg-indigo-700"
            >
              Watch Clips on YouGlish
            </button>
          </div>
        )}
        <div id={containerId} className="flex justify-center overflow-hidden" />
      </div>
    </div>
  );
}
