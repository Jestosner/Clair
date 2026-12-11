import { useEffect, useState } from "react";
import {
  AlertCircle,
  BookmarkCheck,
  BookmarkPlus,
  ExternalLink,
  MessageSquarePlus,
  Pin,
  PinOff,
  RefreshCw,
  Send,
  X,
} from "lucide-react";

import { clairApi, parseCommandError } from "../lib/api";
import type { CommandError, LookupResult, LookupSnapshot, NewFlashcard } from "../types/clair";
import { ExplanationCard } from "./ExplanationCard";

export function PopupView() {
  const [snapshot, setSnapshot] = useState<LookupSnapshot>({ status: "idle" });
  const [pinned, setPinned] = useState(false);

  // Optional conversation context + follow-up question
  const [showContextBar, setShowContextBar] = useState(false);
  const [extraContext, setExtraContext] = useState("");
  const [followUp, setFollowUp] = useState("");
  const [manualInput, setManualInput] = useState("");
  const [busyFollowUp, setBusyFollowUp] = useState(false);

  // Editable Save Card drawer
  const [saveOpen, setSaveOpen] = useState(false);
  const [draft, setDraft] = useState<NewFlashcard | null>(null);
  const [saveStatus, setSaveStatus] = useState<"idle" | "saving" | "saved">("idle");
  const [saveError, setSaveError] = useState<CommandError | null>(null);

  useEffect(() => {
    let active = true;
    clairApi.getLatestLookup().then((initial) => {
      if (active) {
        setSnapshot(initial);
      }
    });

    const unlistenPromise = clairApi.onLookupUpdated((next) => {
      setSnapshot(next);
      setSaveOpen(false);
      setSaveStatus("idle");
      setSaveError(null);
      setFollowUp("");
    });

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        void clairApi.hidePopup();
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      active = false;
      window.removeEventListener("keydown", onKeyDown);
      void unlistenPromise.then((unlisten) => unlisten());
    };
  }, []);

  const togglePin = async () => {
    const next = !pinned;
    setPinned(next);
    await clairApi.setPopupPinned(next);
  };

  const runExplain = async (opts: {
    phrase: string;
    context?: string | null;
    followUpQuestion?: string | null;
    previousExplanation?: LookupResult["explanation"] | null;
    forceRefresh?: boolean;
  }) => {
    setBusyFollowUp(true);
    setSaveError(null);
    try {
      const result = await clairApi.explainText(opts);
      setSnapshot({ status: "ready", result });
      setFollowUp("");
    } catch (err) {
      setSnapshot({
        status: "error",
        phrase: opts.phrase,
        error: parseCommandError(err),
      });
    } finally {
      setBusyFollowUp(false);
    }
  };

  const openSaveDrawer = (result: LookupResult) => {
    const primaryExample = result.explanation.examples[0] ?? null;
    const notesText = result.explanation.grammar_notes.join("\n• ");
    setDraft({
      source_lang: result.sourceLang,
      target_lang: result.targetLang,
      phrase: result.phrase,
      context_sentence: result.context ?? (extraContext.trim() || null),
      meaning: result.explanation.meaning,
      literal_translation: result.explanation.literal_translation,
      register: result.explanation.register,
      notes: notesText ? `• ${notesText}` : null,
      example: primaryExample,
    });
    setSaveError(null);
    setSaveStatus("idle");
    setSaveOpen(true);
  };

  const handleSaveCard = async () => {
    if (!draft) return;
    setSaveStatus("saving");
    setSaveError(null);
    try {
      const saved = await clairApi.saveFlashcard(draft);
      setSaveStatus("saved");
      setSaveOpen(false);
      if (snapshot.status === "ready") {
        setSnapshot({
          status: "ready",
          result: { ...snapshot.result, existingCardId: saved.id },
        });
      }
    } catch (err) {
      setSaveStatus("idle");
      setSaveError(parseCommandError(err));
    }
  };

  const activeResult = snapshot.status === "ready" ? snapshot.result : null;

  return (
    <div className="flex h-screen flex-col overflow-hidden rounded-xl border border-slate-200/90 bg-slate-50 shadow-2xl dark:border-slate-700/80 dark:bg-slate-950">
      {/* Draggable Borderless Header */}
      <header
        data-tauri-drag-region
        className="flex shrink-0 items-center justify-between border-b border-slate-200 bg-white/95 px-3 py-2 select-none dark:border-slate-800 dark:bg-slate-900/95"
      >
        <div data-tauri-drag-region className="flex items-center gap-2">
          <span className="flex h-5 w-5 items-center justify-center rounded-md bg-gradient-to-br from-blue-900 to-indigo-600 text-[11px] font-bold text-amber-300 shadow-sm">
            C
          </span>
          <span className="text-xs font-semibold tracking-tight text-slate-800 dark:text-slate-100">
            Clair
          </span>
          {activeResult && (
            <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-slate-600 dark:bg-slate-800 dark:text-slate-300">
              {activeResult.sourceLang} → {activeResult.targetLang}
            </span>
          )}
          {activeResult?.fromCache && (
            <span className="rounded bg-emerald-50 px-1.5 py-0.5 text-[10px] font-medium text-emerald-700 dark:bg-emerald-950/70 dark:text-emerald-300">
              Cached
            </span>
          )}
          {!activeResult?.fromCache && activeResult?.providerUsed && (
            <span
              title={`Answered by ${activeResult.providerUsed}`}
              className="max-w-[130px] truncate rounded bg-indigo-50 px-1.5 py-0.5 font-mono text-[9px] font-medium text-indigo-700 dark:bg-indigo-950/70 dark:text-indigo-300"
            >
              {activeResult.providerUsed}
            </span>
          )}
        </div>

        <div className="flex items-center gap-1">
          {activeResult && (
            <button
              type="button"
              onClick={() =>
                void runExplain({
                  phrase: activeResult.phrase,
                  context: extraContext.trim() || activeResult.context,
                  forceRefresh: true,
                })
              }
              disabled={busyFollowUp}
              title="Refresh explanation from Gemini"
              className="rounded p-1 text-slate-500 transition hover:bg-slate-100 hover:text-indigo-600 disabled:opacity-50 dark:text-slate-400 dark:hover:bg-slate-800"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${busyFollowUp ? "animate-spin" : ""}`} />
            </button>
          )}
          <button
            type="button"
            onClick={() => void togglePin()}
            title={pinned ? "Unpin popup (dismiss on click away)" : "Pin popup on top"}
            className={`rounded p-1 transition hover:bg-slate-100 dark:hover:bg-slate-800 ${
              pinned ? "text-indigo-600 dark:text-indigo-400" : "text-slate-500 dark:text-slate-400"
            }`}
          >
            {pinned ? <Pin className="h-3.5 w-3.5" /> : <PinOff className="h-3.5 w-3.5" />}
          </button>
          <button
            type="button"
            onClick={() => void clairApi.openCompanionWindow()}
            title="Open Clair Studio (Review & Settings)"
            className="rounded p-1 text-slate-500 transition hover:bg-slate-100 hover:text-indigo-600 dark:text-slate-400 dark:hover:bg-slate-800"
          >
            <ExternalLink className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={() => void clairApi.hidePopup()}
            title="Close (Esc)"
            className="rounded p-1 text-slate-500 transition hover:bg-rose-50 hover:text-rose-600 dark:text-slate-400 dark:hover:bg-rose-950/60"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </header>

      {/* Main Scrollable Content */}
      <main className="flex-1 overflow-y-auto p-3.5">
        {snapshot.status === "idle" && (
          <div className="flex h-full flex-col items-center justify-center gap-3 text-center">
            <p className="text-sm font-medium text-slate-700 dark:text-slate-200">
              Highlight French text anywhere and press your hotkey
            </p>
            <p className="text-xs text-slate-500 dark:text-slate-400">
              Or test a phrase right here:
            </p>
            <form
              className="flex w-full max-w-xs gap-1.5"
              onSubmit={(e) => {
                e.preventDefault();
                if (manualInput.trim()) {
                  void runExplain({ phrase: manualInput.trim() });
                }
              }}
            >
              <input
                type="text"
                value={manualInput}
                onChange={(e) => setManualInput(e.target.value)}
                placeholder="e.g. poser un lapin"
                className="flex-1 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-900"
              />
              <button
                type="submit"
                disabled={busyFollowUp}
                className="rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
              >
                Explain
              </button>
            </form>
          </div>
        )}

        {snapshot.status === "loading" && (
          <div className="space-y-3">
            <div className="text-sm font-semibold text-slate-800 dark:text-slate-100">
              “{snapshot.phrase}”
            </div>
            <div className="animate-pulse space-y-2.5">
              <div className="h-14 rounded-xl bg-indigo-100/70 dark:bg-indigo-950/50" />
              <div className="h-4 w-1/3 rounded bg-slate-200 dark:bg-slate-800" />
              <div className="h-12 rounded-lg bg-slate-200/80 dark:bg-slate-800/80" />
              <div className="h-4 w-1/2 rounded bg-slate-200 dark:bg-slate-800" />
              <div className="h-10 rounded-lg bg-slate-200/70 dark:bg-slate-800/70" />
            </div>
          </div>
        )}

        {snapshot.status === "error" && (
          <div className="space-y-3 rounded-xl border border-rose-200 bg-rose-50/80 p-3.5 dark:border-rose-900/70 dark:bg-rose-950/40">
            <div className="flex items-start gap-2 text-rose-700 dark:text-rose-300">
              <AlertCircle className="mt-0.5 h-4 w-4 shrink-0" />
              <div className="space-y-1 text-xs">
                <p className="font-semibold">
                  {snapshot.error.code === "ai_auth_missing" ||
                  snapshot.error.code === "ai_auth_invalid"
                    ? "Gemini API key required"
                    : snapshot.error.code === "ai_rate_limited"
                      ? "Gemini rate limit reached"
                      : snapshot.error.code === "empty_selection"
                        ? "No highlighted text detected"
                        : "Could not explain selection"}
                </p>
                <p className="leading-relaxed opacity-90">{snapshot.error.message}</p>
                {snapshot.error.retryAfterSecs && (
                  <p className="font-medium">
                    Try again in ~{snapshot.error.retryAfterSecs} seconds.
                  </p>
                )}
              </div>
            </div>

            <div className="flex flex-wrap gap-2">
              {(snapshot.error.code === "ai_auth_missing" ||
                snapshot.error.code === "ai_auth_invalid") && (
                <button
                  type="button"
                  onClick={() => void clairApi.openCompanionWindow()}
                  className="rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-700"
                >
                  Open Settings to Add Key
                </button>
              )}
              {snapshot.phrase && (
                <button
                  type="button"
                  onClick={() =>
                    void runExplain({ phrase: snapshot.phrase!, forceRefresh: true })
                  }
                  className="rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200"
                >
                  Retry
                </button>
              )}
            </div>

            {snapshot.error.code === "empty_selection" && (
              <form
                className="flex gap-1.5 pt-1"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (manualInput.trim()) {
                    void runExplain({ phrase: manualInput.trim() });
                  }
                }}
              >
                <input
                  type="text"
                  value={manualInput}
                  onChange={(e) => setManualInput(e.target.value)}
                  placeholder="Type or paste a French phrase…"
                  className="flex-1 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-900"
                />
                <button
                  type="submit"
                  disabled={busyFollowUp}
                  className="rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
                >
                  Explain
                </button>
              </form>
            )}
          </div>
        )}

        {activeResult && (
          <div className="space-y-4">
            <ExplanationCard
              phrase={activeResult.phrase}
              sourceLang={activeResult.sourceLang}
              explanation={activeResult.explanation}
              compact
            />

            {/* Editable Save Card Drawer */}
            {saveOpen && draft && (
              <div className="space-y-2.5 rounded-xl border border-indigo-200 bg-white p-3 shadow-sm dark:border-indigo-900 dark:bg-slate-900">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-semibold text-indigo-700 dark:text-indigo-300">
                    Edit Card Before Saving ({draft.source_lang.toUpperCase()})
                  </span>
                  <button
                    type="button"
                    onClick={() => setSaveOpen(false)}
                    className="text-xs text-slate-400 hover:text-slate-600"
                  >
                    Cancel
                  </button>
                </div>

                <label className="block space-y-1 text-[11px] font-medium text-slate-600 dark:text-slate-300">
                  Front (Phrase)
                  <input
                    type="text"
                    value={draft.phrase}
                    onChange={(e) => setDraft({ ...draft, phrase: e.target.value })}
                    className="w-full rounded-lg border border-slate-300 bg-slate-50 px-2.5 py-1.5 text-xs text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                  />
                </label>

                <label className="block space-y-1 text-[11px] font-medium text-slate-600 dark:text-slate-300">
                  Back (Meaning)
                  <textarea
                    rows={2}
                    value={draft.meaning}
                    onChange={(e) => setDraft({ ...draft, meaning: e.target.value })}
                    className="w-full rounded-lg border border-slate-300 bg-slate-50 px-2.5 py-1.5 text-xs text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                  />
                </label>

                <label className="block space-y-1 text-[11px] font-medium text-slate-600 dark:text-slate-300">
                  Conversation Context (optional)
                  <input
                    type="text"
                    value={draft.context_sentence ?? ""}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        context_sentence: e.target.value || null,
                      })
                    }
                    placeholder="Surrounding sentence from the conversation"
                    className="w-full rounded-lg border border-slate-300 bg-slate-50 px-2.5 py-1.5 text-xs text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                  />
                </label>

                {saveError && (
                  <p className="text-xs font-medium text-rose-600 dark:text-rose-400">
                    {saveError.code === "duplicate_card"
                      ? "You already saved this phrase in your deck!"
                      : saveError.message}
                  </p>
                )}

                <button
                  type="button"
                  onClick={() => void handleSaveCard()}
                  disabled={saveStatus === "saving"}
                  className="w-full rounded-lg bg-indigo-600 py-1.5 text-xs font-semibold text-white transition hover:bg-indigo-700 disabled:opacity-50"
                >
                  {saveStatus === "saving" ? "Saving…" : "Save to Flashcard Deck"}
                </button>
              </div>
            )}

            {/* Collapsible Context & Follow-up Question Input */}
            {showContextBar && (
              <form
                className="space-y-2 rounded-xl border border-slate-200 bg-white p-2.5 dark:border-slate-800 dark:bg-slate-900"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (!followUp.trim() && !extraContext.trim()) return;
                  void runExplain({
                    phrase: activeResult.phrase,
                    context: extraContext.trim() || activeResult.context,
                    followUpQuestion: followUp.trim() || null,
                    previousExplanation: activeResult.explanation,
                  });
                }}
              >
                <input
                  type="text"
                  value={extraContext}
                  onChange={(e) => setExtraContext(e.target.value)}
                  placeholder="Optional: paste surrounding conversation context…"
                  className="w-full rounded-lg border border-slate-200 bg-slate-50 px-2.5 py-1.5 text-xs outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950"
                />
                <div className="flex gap-1.5">
                  <input
                    type="text"
                    value={followUp}
                    onChange={(e) => setFollowUp(e.target.value)}
                    placeholder="Ask a follow-up (e.g. Why 'en' instead of 'y'?)"
                    className="flex-1 rounded-lg border border-slate-200 bg-slate-50 px-2.5 py-1.5 text-xs outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950"
                  />
                  <button
                    type="submit"
                    disabled={busyFollowUp}
                    className="inline-flex items-center gap-1 rounded-lg bg-indigo-600 px-2.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
                  >
                    <Send className="h-3.5 w-3.5" />
                  </button>
                </div>
              </form>
            )}
          </div>
        )}
      </main>

      {/* Footer Action Bar */}
      {activeResult && (
        <footer className="flex shrink-0 items-center justify-between border-t border-slate-200 bg-white/95 px-3 py-2 dark:border-slate-800 dark:bg-slate-900/95">
          <button
            type="button"
            onClick={() => setShowContextBar((prev) => !prev)}
            className={`inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-xs font-medium transition ${
              showContextBar
                ? "bg-indigo-50 text-indigo-700 dark:bg-indigo-950 dark:text-indigo-300"
                : "text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
            }`}
          >
            <MessageSquarePlus className="h-3.5 w-3.5" />
            Context / Ask
          </button>

          {activeResult.existingCardId ? (
            <button
              type="button"
              onClick={() => void clairApi.openCompanionWindow()}
              className="inline-flex items-center gap-1.5 rounded-lg border border-emerald-200 bg-emerald-50 px-3 py-1.5 text-xs font-semibold text-emerald-700 dark:border-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-300"
            >
              <BookmarkCheck className="h-3.5 w-3.5" />
              Saved in Deck
            </button>
          ) : (
            <button
              type="button"
              onClick={() => openSaveDrawer(activeResult)}
              className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white shadow-sm transition hover:bg-indigo-700"
            >
              <BookmarkPlus className="h-3.5 w-3.5" />
              Save Card
            </button>
          )}
        </footer>
      )}
    </div>
  );
}
