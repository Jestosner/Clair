import { useCallback, useEffect, useState } from "react";
import { CheckCircle2, Flame, Layers, Search, Sparkles } from "lucide-react";

import { clairApi, parseCommandError } from "../lib/api";
import type {
  Flashcard,
  LookupResult,
  RatingPreview,
  ReviewRating,
  StudyStats,
} from "../types/clair";
import { ExplanationCard } from "./ExplanationCard";
import { RegisterBadge, SpeakButton } from "./RegisterBadge";
import { RealClipsButton } from "./YouGlishPanel";

export function ReviewTab({
  onGoToSettings,
}: {
  onGoToSettings: () => void;
}) {
  const [stats, setStats] = useState<StudyStats | null>(null);
  const [dueCards, setDueCards] = useState<Flashcard[]>([]);
  const [revealed, setRevealed] = useState(false);
  const [preview, setPreview] = useState<RatingPreview | null>(null);
  const [submitting, setSubmitting] = useState(false);

  // Built-in quick lookup playground right inside the Studio
  const [quickPhrase, setQuickPhrase] = useState("");
  const [quickContext, setQuickContext] = useState("");
  const [quickLoading, setQuickLoading] = useState(false);
  const [quickResult, setQuickResult] = useState<LookupResult | null>(null);
  const [quickError, setQuickError] = useState<string | null>(null);
  const [quickSaved, setQuickSaved] = useState(false);

  const loadQueue = useCallback(async () => {
    const [nextStats, cards] = await Promise.all([
      clairApi.getStudyStats(),
      clairApi.listDueFlashcards(undefined, 50),
    ]);
    setStats(nextStats);
    setDueCards(cards);
    setRevealed(false);
    setPreview(null);
  }, []);

  useEffect(() => {
    void loadQueue();
  }, [loadQueue]);

  const currentCard = dueCards[0] ?? null;

  useEffect(() => {
    if (!currentCard) {
      setPreview(null);
      return;
    }
    void clairApi.previewCardRatings(currentCard.id).then(setPreview);
  }, [currentCard]);

  const handleGrade = useCallback(
    async (rating: ReviewRating) => {
      if (!currentCard || submitting) return;
      setSubmitting(true);
      try {
        await clairApi.submitReview(currentCard.id, rating);
        await loadQueue();
      } finally {
        setSubmitting(false);
      }
    },
    [currentCard, loadQueue, submitting],
  );

  // Anki-style keyboard shortcuts: Space to reveal, 1/2/3/4 to rate
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) {
        return;
      }
      if (!currentCard) return;

      if (!revealed && (event.code === "Space" || event.key === "Enter")) {
        event.preventDefault();
        setRevealed(true);
      } else if (revealed) {
        if (event.key === "1") void handleGrade("again");
        if (event.key === "2") void handleGrade("hard");
        if (event.key === "3") void handleGrade("good");
        if (event.key === "4") void handleGrade("easy");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [currentCard, revealed, handleGrade]);

  const runQuickLookup = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!quickPhrase.trim()) return;
    setQuickLoading(true);
    setQuickError(null);
    setQuickSaved(false);
    try {
      const res = await clairApi.explainText({
        phrase: quickPhrase.trim(),
        context: quickContext.trim() || null,
      });
      setQuickResult(res);
      setQuickSaved(Boolean(res.existingCardId));
    } catch (err) {
      const parsed = parseCommandError(err);
      setQuickError(parsed.message);
      setQuickResult(null);
    } finally {
      setQuickLoading(false);
    }
  };

  const saveQuickCard = async () => {
    if (!quickResult) return;
    try {
      await clairApi.saveFlashcard({
        source_lang: quickResult.sourceLang,
        target_lang: quickResult.targetLang,
        phrase: quickResult.phrase,
        context_sentence: quickResult.context,
        meaning: quickResult.explanation.meaning,
        literal_translation: quickResult.explanation.literal_translation,
        register: quickResult.explanation.register,
        notes: quickResult.explanation.grammar_notes.join("\n") || null,
        example: quickResult.explanation.examples[0] ?? null,
      });
      setQuickSaved(true);
      await loadQueue();
    } catch (err) {
      setQuickError(parseCommandError(err).message);
    }
  };

  return (
    <div className="space-y-6">
      {/* Study KPI Row */}
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
        <StatCard label="Due Now" value={stats?.due_now ?? 0} accent="indigo" />
        <StatCard label="Reviewed Today" value={stats?.reviewed_today ?? 0} accent="emerald" />
        <StatCard label="Total Cards" value={stats?.total_cards ?? 0} accent="slate" />
        <StatCard label="Mastered" value={stats?.mastered_cards ?? 0} accent="amber" />
      </div>

      {/* Active Anki-style FSRS Review Card */}
      {currentCard ? (
        <div className="overflow-hidden rounded-2xl border border-slate-200 bg-white shadow-sm dark:border-slate-800 dark:bg-slate-900">
          <div className="flex items-center justify-between border-b border-slate-100 px-5 py-3 text-xs text-slate-500 dark:border-slate-800 dark:text-slate-400">
            <span className="inline-flex items-center gap-1.5 font-medium">
              <Layers className="h-3.5 w-3.5 text-indigo-500" />
              {dueCards.length} remaining in queue · {currentCard.source_lang.toUpperCase()} →{" "}
              {currentCard.target_lang.toUpperCase()}
            </span>
            <RegisterBadge register={currentCard.register} />
          </div>

          <div className="space-y-4 p-6 text-center">
            <div className="flex flex-wrap items-center justify-center gap-2.5">
              <h2 className="text-2xl font-bold tracking-tight text-slate-900 dark:text-slate-50">
                {currentCard.phrase}
              </h2>
              <SpeakButton text={currentCard.phrase} lang={currentCard.source_lang} compact />
              <RealClipsButton phrase={currentCard.phrase} lang={currentCard.source_lang} compact />
            </div>

            {currentCard.context_sentence && (
              <p className="mx-auto max-w-lg rounded-lg bg-slate-50 px-3.5 py-2 text-sm italic text-slate-600 dark:bg-slate-800/70 dark:text-slate-300">
                “{currentCard.context_sentence}”
              </p>
            )}

            {revealed ? (
              <div className="mx-auto mt-5 max-w-xl space-y-3 border-t border-slate-100 pt-5 text-left dark:border-slate-800">
                <div className="rounded-xl bg-indigo-50/75 p-4 dark:bg-indigo-950/40">
                  <p className="text-base font-semibold text-slate-900 dark:text-slate-50">
                    {currentCard.meaning}
                  </p>
                  {currentCard.literal_translation && (
                    <p className="mt-1 text-xs italic text-indigo-700 dark:text-indigo-300">
                      Literally: “{currentCard.literal_translation}”
                    </p>
                  )}
                </div>

                {currentCard.notes && (
                  <p className="whitespace-pre-line text-xs leading-relaxed text-slate-600 dark:text-slate-300">
                    {currentCard.notes}
                  </p>
                )}

                {currentCard.example && (
                  <div className="flex items-start justify-between gap-2 rounded-lg border border-slate-200 px-3.5 py-2.5 text-xs dark:border-slate-800">
                    <div>
                      <p className="font-medium text-slate-900 dark:text-slate-100">
                        {currentCard.example.source}
                      </p>
                      <p className="mt-0.5 text-slate-500 dark:text-slate-400">
                        {currentCard.example.translation}
                      </p>
                    </div>
                    <SpeakButton
                      text={currentCard.example.source}
                      lang={currentCard.source_lang}
                      compact
                    />
                  </div>
                )}

                <div className="grid grid-cols-4 gap-2 pt-3">
                  <RatingButton
                    shortcut="1"
                    label="Again"
                    interval={preview?.again ?? "…"}
                    tone="rose"
                    disabled={submitting}
                    onClick={() => void handleGrade("again")}
                  />
                  <RatingButton
                    shortcut="2"
                    label="Hard"
                    interval={preview?.hard ?? "…"}
                    tone="amber"
                    disabled={submitting}
                    onClick={() => void handleGrade("hard")}
                  />
                  <RatingButton
                    shortcut="3"
                    label="Good"
                    interval={preview?.good ?? "…"}
                    tone="indigo"
                    disabled={submitting}
                    onClick={() => void handleGrade("good")}
                  />
                  <RatingButton
                    shortcut="4"
                    label="Easy"
                    interval={preview?.easy ?? "…"}
                    tone="emerald"
                    disabled={submitting}
                    onClick={() => void handleGrade("easy")}
                  />
                </div>
              </div>
            ) : (
              <div className="pt-4">
                <button
                  type="button"
                  onClick={() => setRevealed(true)}
                  className="rounded-xl bg-indigo-600 px-6 py-2.5 text-sm font-semibold text-white shadow-sm transition hover:bg-indigo-700"
                >
                  Show Answer <span className="ml-1.5 text-xs opacity-75">(Space)</span>
                </button>
              </div>
            )}
          </div>
        </div>
      ) : (
        <div className="flex flex-col items-center rounded-2xl border border-dashed border-slate-300 bg-white p-8 text-center dark:border-slate-800 dark:bg-slate-900/60">
          <CheckCircle2 className="h-9 w-9 text-emerald-500" />
          <h3 className="mt-3 text-base font-semibold text-slate-900 dark:text-slate-100">
            All caught up for now!
          </h3>
          <p className="mt-1 max-w-md text-xs leading-relaxed text-slate-500 dark:text-slate-400">
            Highlight any French expression in your browser, chat, or PDF and press your global
            hotkey (default <kbd className="rounded bg-slate-100 px-1.5 py-0.5 font-mono dark:bg-slate-800">Ctrl+Alt+T</kbd>) to decode idioms and save new flashcards.
          </p>
        </div>
      )}

      {/* Quick In-App Lookup Sandbox */}
      <section className="rounded-2xl border border-slate-200 bg-white p-5 shadow-sm dark:border-slate-800 dark:bg-slate-900">
        <div className="mb-3 flex items-center justify-between">
          <h3 className="flex items-center gap-2 text-sm font-semibold text-slate-900 dark:text-slate-100">
            <Sparkles className="h-4 w-4 text-amber-500" />
            Quick Lookup Playground
          </h3>
          <span className="text-[11px] text-slate-400">Decode a French phrase right here</span>
        </div>

        <form onSubmit={runQuickLookup} className="space-y-2">
          <div className="flex gap-2">
            <div className="relative flex-1">
              <Search className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-slate-400" />
              <input
                type="text"
                value={quickPhrase}
                onChange={(e) => setQuickPhrase(e.target.value)}
                placeholder="Try: Il m'a posé un lapin, avoir le cafard, chuis crevé…"
                className="w-full rounded-xl border border-slate-200 bg-slate-50 py-2 pr-3 pl-9 text-sm outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
            <button
              type="submit"
              disabled={quickLoading}
              className="rounded-xl bg-indigo-600 px-4 py-2 text-sm font-semibold text-white transition hover:bg-indigo-700 disabled:opacity-50"
            >
              {quickLoading ? "Decoding…" : "Explain"}
            </button>
          </div>
          <input
            type="text"
            value={quickContext}
            onChange={(e) => setQuickContext(e.target.value)}
            placeholder="Optional surrounding conversation context…"
            className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-1.5 text-xs outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950"
          />
        </form>

        {quickError && (
          <div className="mt-3 flex items-center justify-between rounded-xl border border-rose-200 bg-rose-50 px-3.5 py-2.5 text-xs text-rose-700 dark:border-rose-900 dark:bg-rose-950/50 dark:text-rose-300">
            <span>{quickError}</span>
            {quickError.toLowerCase().includes("api key") && (
              <button
                type="button"
                onClick={onGoToSettings}
                className="ml-3 shrink-0 rounded-lg bg-indigo-600 px-2.5 py-1 font-semibold text-white hover:bg-indigo-700"
              >
                Open Settings
              </button>
            )}
          </div>
        )}

        {quickResult && (
          <div className="mt-4 space-y-3 border-t border-slate-100 pt-4 dark:border-slate-800">
            <ExplanationCard
              phrase={quickResult.phrase}
              sourceLang={quickResult.sourceLang}
              explanation={quickResult.explanation}
            />
            <div className="flex justify-end">
              {quickSaved ? (
                <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-emerald-600 dark:text-emerald-400">
                  <Flame className="h-3.5 w-3.5" />
                  Saved in your flashcard deck
                </span>
              ) : (
                <button
                  type="button"
                  onClick={() => void saveQuickCard()}
                  className="rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-indigo-700"
                >
                  Save to Flashcard Deck
                </button>
              )}
            </div>
          </div>
        )}
      </section>
    </div>
  );
}

function StatCard({
  label,
  value,
  accent,
}: {
  label: string;
  value: number;
  accent: "indigo" | "emerald" | "slate" | "amber";
}) {
  const colors = {
    indigo: "text-indigo-600 dark:text-indigo-400",
    emerald: "text-emerald-600 dark:text-emerald-400",
    slate: "text-slate-900 dark:text-slate-100",
    amber: "text-amber-600 dark:text-amber-400",
  };
  return (
    <div className="rounded-xl border border-slate-200 bg-white px-4 py-3 shadow-xs dark:border-slate-800 dark:bg-slate-900">
      <div className="text-[11px] font-medium uppercase tracking-wider text-slate-500 dark:text-slate-400">
        {label}
      </div>
      <div className={`mt-1 text-2xl font-bold tracking-tight ${colors[accent]}`}>{value}</div>
    </div>
  );
}

function RatingButton({
  shortcut,
  label,
  interval,
  tone,
  disabled,
  onClick,
}: {
  shortcut: string;
  label: string;
  interval: string;
  tone: "rose" | "amber" | "indigo" | "emerald";
  disabled: boolean;
  onClick: () => void;
}) {
  const styles = {
    rose: "border-rose-200 bg-rose-50 text-rose-700 hover:bg-rose-100 dark:border-rose-900/70 dark:bg-rose-950/50 dark:text-rose-300",
    amber:
      "border-amber-200 bg-amber-50 text-amber-800 hover:bg-amber-100 dark:border-amber-900/70 dark:bg-amber-950/50 dark:text-amber-300",
    indigo:
      "border-indigo-200 bg-indigo-50 text-indigo-700 hover:bg-indigo-100 dark:border-indigo-900/70 dark:bg-indigo-950/50 dark:text-indigo-300",
    emerald:
      "border-emerald-200 bg-emerald-50 text-emerald-700 hover:bg-emerald-100 dark:border-emerald-900/70 dark:bg-emerald-950/50 dark:text-emerald-300",
  };
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      className={`flex flex-col items-center rounded-xl border px-2 py-2 transition disabled:opacity-50 ${styles[tone]}`}
    >
      <span className="text-xs font-bold">
        {label} <span className="opacity-60">[{shortcut}]</span>
      </span>
      <span className="mt-0.5 text-[11px] font-medium opacity-80">{interval}</span>
    </button>
  );
}
