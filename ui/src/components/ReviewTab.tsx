import { useCallback, useEffect, useState } from "react";
import { CheckCircle2, Search } from "lucide-react";

import { clairApi } from "../lib/api";
import type { Flashcard, RatingPreview, ReviewRating, StudyStats } from "../types/clair";
import { RegisterBadge, SpeakButton } from "./RegisterBadge";
import { RealClipsButton } from "./RealClipsButton";

export function ReviewTab({
  hotkey,
  onDueChanged,
}: {
  hotkey: string;
  onDueChanged: () => void;
}) {
  const [loading, setLoading] = useState(true);
  const [stats, setStats] = useState<StudyStats | null>(null);
  const [dueCards, setDueCards] = useState<Flashcard[]>([]);
  const [sessionInitialDue, setSessionInitialDue] = useState<number>(0);
  const [sessionReviewed, setSessionReviewed] = useState<number>(0);
  const [revealed, setRevealed] = useState(false);
  const [preview, setPreview] = useState<RatingPreview | null>(null);
  const [submitting, setSubmitting] = useState(false);

  // Voluntary extra practice queue when user clicks "Review again" at 0 due
  const [practiceCards, setPracticeCards] = useState<Flashcard[] | null>(null);
  const [practiceIndex, setPracticeIndex] = useState(0);

  const loadQueue = useCallback(async (resetSession = false) => {
    try {
      const [nextStats, cards] = await Promise.all([
        clairApi.getStudyStats(),
        clairApi.listDueFlashcards(undefined, 50),
      ]);
      setStats(nextStats);
      setDueCards(cards);
      if (resetSession) {
        setSessionInitialDue(nextStats.due_now);
        setSessionReviewed(0);
      }
      setRevealed(false);
      setPreview(null);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadQueue(true);
  }, [loadQueue]);

  useEffect(() => {
    const unlistenPromise = clairApi
      .onCardsChanged(() => {
        void loadQueue(false);
      })
      .catch(() => () => {});
    return () => {
      void unlistenPromise.then((unlisten) => unlisten());
    };
  }, [loadQueue]);

  const inPractice = practiceCards !== null && practiceIndex < practiceCards.length;
  const currentCard = inPractice ? practiceCards[practiceIndex] : (dueCards[0] ?? null);

  useEffect(() => {
    if (!currentCard) {
      setPreview(null);
      return;
    }
    void clairApi
      .previewCardRatings(currentCard.id)
      .then(setPreview)
      .catch(() => setPreview(null));
  }, [currentCard]);

  const handleGrade = useCallback(
    async (rating: ReviewRating) => {
      if (!currentCard || submitting) return;

      if (inPractice && practiceCards) {
        setRevealed(false);
        if (practiceIndex + 1 >= practiceCards.length) {
          setPracticeCards(null);
          setPracticeIndex(0);
        } else {
          setPracticeIndex((prev) => prev + 1);
        }
        return;
      }

      setSubmitting(true);
      try {
        await clairApi.submitReview(currentCard.id, rating);
        setSessionReviewed((prev) => prev + 1);
        await loadQueue(false);
        onDueChanged();
      } finally {
        setSubmitting(false);
      }
    },
    [currentCard, inPractice, loadQueue, onDueChanged, practiceCards, practiceIndex, submitting],
  );

  const handlePracticeAgain = async () => {
    const allCards = await clairApi.listFlashcards();
    if (allCards.length === 0) {
      void clairApi.openPopupWindow();
      return;
    }
    setPracticeCards(allCards.slice(0, 20));
    setPracticeIndex(0);
    setRevealed(false);
  };

  // Anki-style keyboard shortcuts: Space/Enter to flip, 1/2/3/4 to rate
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA", "SELECT", "BUTTON"].includes(target.tagName)) {
        if (target.tagName !== "BUTTON" || event.code !== "Space") {
          return;
        }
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

  const dueCount = stats?.due_now ?? dueCards.length;
  const queueTotal = inPractice
    ? practiceCards.length
    : Math.max(sessionInitialDue, dueCount + sessionReviewed, 1);
  const queuePos = inPractice
    ? practiceIndex + 1
    : Math.min(sessionReviewed + 1, queueTotal);

  return (
    <div className="flex min-h-full flex-col items-center justify-between gap-[24px] px-[40px] pt-[8px] pb-[28px]">
      {/* Page Header */}
      <div className="flex w-full items-center justify-between">
        <h1 className="text-[22px] font-bold leading-[28px] tracking-[-0.4px] text-[var(--clair-text-primary)]">
          Review
        </h1>
        <span className="text-[12px] leading-[18px] text-[var(--clair-text-muted)]">
          {dueCount} due
        </span>
      </div>

      {/* Center Review Card (Loading / Front / Revealed / Caught Up) */}
      {loading ? (
        <div
          aria-busy="true"
          className="flex w-full animate-pulse flex-col items-center gap-[18px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[40px] py-[84px] shadow-[var(--clair-shadow-card)]"
        >
          <div className="h-[28px] w-[220px] rounded-[8px] bg-[var(--clair-bg-subtle)]" />
          <div className="h-[14px] w-[300px] rounded-[8px] bg-[var(--clair-bg-subtle)]" />
          <div className="mt-[8px] h-[34px] w-[124px] rounded-[10px] bg-[var(--clair-bg-brand-soft)]" />
        </div>
      ) : currentCard ? (
        <div className="w-full overflow-hidden rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] shadow-[var(--clair-shadow-card)]">
          {/* Card Top Bar */}
          <div className="flex items-center justify-between px-[24px] py-[14px]">
            <span className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
              {queuePos} / {queueTotal} &nbsp;·&nbsp; {currentCard.source_lang.toUpperCase()}
              {inPractice ? "  ·  Practice" : ""}
            </span>
            <RegisterBadge register={currentCard.register} />
          </div>

          <div className="h-px w-full bg-[var(--clair-border-subtle)]" />

          {/* Card Body */}
          <div
            className={`flex flex-col items-center px-[40px] ${
              revealed ? "gap-[16px] py-[28px]" : "gap-[20px] pt-[64px] pb-[56px]"
            }`}
          >
            {/* Phrase + Speak + Real Clips */}
            <div className="flex flex-wrap items-center justify-center gap-[12px]">
              <h2
                dir="auto"
                className="font-display text-center text-[32px] font-bold leading-[38px] tracking-[0.4px] text-[var(--clair-text-primary)]"
              >
                {currentCard.phrase}
              </h2>
              <div className="flex items-center gap-[8px]">
                <SpeakButton
                  text={currentCard.phrase}
                  lang={currentCard.source_lang}
                  size="lg"
                />
                <RealClipsButton
                  phrase={currentCard.phrase}
                  lang={currentCard.source_lang}
                  size="lg"
                  tone="subtle"
                />
              </div>
            </div>

            {currentCard.context_sentence && (
              <p className="max-w-[520px] text-center text-[14px] italic leading-[20px] text-[var(--clair-text-secondary)]">
                “{currentCard.context_sentence}”
              </p>
            )}

            {revealed ? (
              <>
                <div className="h-px w-full bg-[var(--clair-border-subtle)]" />
                <div className="flex w-full max-w-[560px] flex-col gap-[14px]">
                  {/* Meaning + Literal Accent Bar */}
                  <div className="flex items-stretch gap-[14px]">
                    <div className="w-[3px] shrink-0 rounded-full bg-[var(--clair-bg-brand-solid)]" />
                    <div className="flex min-w-0 flex-1 flex-col gap-[4px] py-[1px]">
                      <p className="text-[15px] font-semibold leading-[21px] tracking-[-0.15px] text-[var(--clair-text-primary)]">
                        {currentCard.meaning}
                      </p>
                      {currentCard.literal_translation && (
                        <p className="text-[14px] italic leading-[20px] text-[var(--clair-text-brand)]">
                          Literally “{currentCard.literal_translation}”
                        </p>
                      )}
                    </div>
                  </div>

                  {currentCard.notes && (
                    <p className="whitespace-pre-line text-[12px] leading-[18px] text-[var(--clair-text-secondary)]">
                      {currentCard.notes}
                    </p>
                  )}

                  {currentCard.example && (
                    <div className="flex items-center justify-between gap-[12px]">
                      <div className="flex min-w-0 flex-1 flex-col gap-[2px]">
                        <p className="text-[12px] leading-[18px] text-[var(--clair-text-primary)]">
                          {currentCard.example.source}
                        </p>
                        <p className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
                          {currentCard.example.translation}
                        </p>
                      </div>
                      <SpeakButton
                        text={currentCard.example.source}
                        lang={currentCard.source_lang}
                        size="sm"
                      />
                    </div>
                  )}

                  {/* FSRS Rating Row */}
                  <div className="grid grid-cols-4 gap-[10px] pt-[6px]">
                    <RatingButton
                      shortcut="1"
                      label="Again"
                      interval={inPractice ? "Retry" : (preview?.again ?? "…")}
                      bgVar="--clair-bg-rose-soft"
                      disabled={submitting}
                      onClick={() => void handleGrade("again")}
                    />
                    <RatingButton
                      shortcut="2"
                      label="Hard"
                      interval={inPractice ? "Next" : (preview?.hard ?? "…")}
                      bgVar="--clair-bg-saffron-soft"
                      disabled={submitting}
                      onClick={() => void handleGrade("hard")}
                    />
                    <RatingButton
                      shortcut="3"
                      label="Good"
                      interval={inPractice ? "Next" : (preview?.good ?? "…")}
                      bgVar="--clair-bg-brand-soft"
                      disabled={submitting}
                      onClick={() => void handleGrade("good")}
                    />
                    <RatingButton
                      shortcut="4"
                      label="Easy"
                      interval={inPractice ? "Next" : (preview?.easy ?? "…")}
                      bgVar="--clair-bg-emerald-soft"
                      disabled={submitting}
                      onClick={() => void handleGrade("easy")}
                    />
                  </div>
                </div>
              </>
            ) : (
              <div className="flex flex-col items-center gap-[8px] pt-[14px]">
                <button
                  type="button"
                  onClick={() => setRevealed(true)}
                  className="inline-flex items-center justify-center rounded-[12px] bg-[var(--clair-bg-brand-solid)] px-[16px] py-[8px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)]"
                >
                  Show answer
                </button>
                <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
                  Click or press Space to flip
                </span>
              </div>
            )}
          </div>
        </div>
      ) : (
        /* All Caught Up Card (Figma Proto / 03) */
        <div className="flex w-full flex-col items-center justify-center gap-[14px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[40px] py-[84px] text-center shadow-[var(--clair-shadow-card)]">
          <CheckCircle2 className="size-[36px] text-[var(--clair-text-emerald)]" />
          <h2 className="font-display text-[26px] font-bold leading-[32px] tracking-[0.3px] text-[var(--clair-text-primary)]">
            All caught up
          </h2>
          <p className="max-w-[380px] text-[13px] leading-[20px] text-[var(--clair-text-secondary)]">
            Highlight text anywhere and press {hotkey} to capture new expressions.
          </p>
          <button
            type="button"
            onClick={() => void handlePracticeAgain()}
            className="mt-[2px] inline-flex items-center justify-center rounded-[8px] bg-[var(--clair-bg-brand-solid)] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)]"
          >
            {stats && stats.total_cards > 0 ? "Review again" : "Open Lookup Popup"}
          </button>
        </div>
      )}

      {/* Bottom Quick Translate Pill (Action_QuickTranslate) */}
      <button
        type="button"
        onClick={() => void clairApi.openPopupWindow()}
        className="flex w-full max-w-[340px] items-center justify-between rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] py-[5px] transition-colors hover:border-[var(--clair-border-brand-focus)]"
      >
        <span className="flex items-center gap-[8px]">
          <Search className="size-[12px] text-[var(--clair-text-muted)]" />
          <span className="text-[11px] leading-[15px] text-[var(--clair-text-muted)]">
            Lookup Popup ({hotkey})
          </span>
        </span>
        <span className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-brand)]">
          Open ↗
        </span>
      </button>
    </div>
  );
}

function RatingButton({
  shortcut,
  label,
  interval,
  bgVar,
  disabled,
  onClick,
}: {
  shortcut: string;
  label: string;
  interval: string;
  bgVar: string;
  disabled: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      style={{ backgroundColor: `var(${bgVar})` }}
      className="flex flex-col items-center justify-center gap-[2px] rounded-[12px] px-[12px] py-[10px] text-[var(--clair-text-primary)] transition-[filter,transform] hover:brightness-95 active:scale-[0.98] disabled:opacity-50 dark:hover:brightness-110"
    >
      <span className="flex items-center gap-[4px]">
        <span className="text-[12px] font-semibold leading-[16px]">{label}</span>
        <span className="text-[10px] font-medium leading-[14px] opacity-65">[{shortcut}]</span>
      </span>
      <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] opacity-85">
        {interval}
      </span>
    </button>
  );
}
