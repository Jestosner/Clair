import { useCallback, useEffect, useState } from "react";
import { CheckCircle2, ChevronDown, Pencil, Search, Trash2 } from "lucide-react";

import { clairApi, type CompanionTab, parseCommandError } from "../lib/api";
import type { Flashcard, RatingPreview, ReviewRating, StudyStats } from "../types/clair";
import { EditCardModal } from "./EditCardModal";
import { OnboardingCard } from "./OnboardingCard";
import { RealClipsButton } from "./RealClipsButton";
import { RegisterBadge, SpeakButton } from "./RegisterBadge";

const ONBOARDING_DISMISSED_KEY = "clair:onboarding_dismissed";

function readOnboardingDismissed(): boolean {
  try {
    return window.localStorage.getItem(ONBOARDING_DISMISSED_KEY) === "1";
  } catch {
    return false;
  }
}

export function ReviewTab({
  hotkey,
  ocrHotkey,
  onDueChanged,
  onNavigateTab,
}: {
  hotkey: string;
  ocrHotkey: string;
  onDueChanged: () => void;
  onNavigateTab: (tab: CompanionTab) => void;
}) {
  const [loading, setLoading] = useState(true);
  const [stats, setStats] = useState<StudyStats | null>(null);
  const [dueCards, setDueCards] = useState<Flashcard[]>([]);
  const [availableTags, setAvailableTags] = useState<string[]>([]);
  const [tagFilter, setTagFilter] = useState("");
  const [sessionInitialDue, setSessionInitialDue] = useState<number>(0);
  const [sessionReviewed, setSessionReviewed] = useState<number>(0);
  const [revealed, setRevealed] = useState(false);
  const [preview, setPreview] = useState<RatingPreview | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [editing, setEditing] = useState<Flashcard | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  // First-run onboarding checklist state (auto-hides once API key + first lookup are done)
  const [onboardingDismissed, setOnboardingDismissed] = useState<boolean>(readOnboardingDismissed);
  const [onboardingInfo, setOnboardingInfo] = useState<{
    loaded: boolean;
    hasApiKey: boolean;
    hasFirstLookup: boolean;
    hasExtras: boolean;
  }>({
    loaded: false,
    hasApiKey: true,
    hasFirstLookup: true,
    hasExtras: false,
  });

  // Voluntary extra practice queue when user clicks "Review again" at 0 due
  const [practiceCards, setPracticeCards] = useState<Flashcard[] | null>(null);
  const [practiceIndex, setPracticeIndex] = useState(0);

  const loadOnboarding = useCallback(async () => {
    if (onboardingDismissed) return;
    try {
      const [gemini, groq, history, ocr, audio] = await Promise.all([
        clairApi.getGeminiApiKeyStatus(),
        clairApi.getGroqApiKeyStatus(),
        clairApi.listLookupHistory(1),
        clairApi.getOcrStatus(),
        clairApi.getAudioStatus(),
      ]);
      setOnboardingInfo({
        loaded: true,
        hasApiKey: gemini.configured || groq.configured,
        hasFirstLookup: history.length > 0,
        hasExtras:
          ocr.installedLanguages.length > 0 || audio.piper.installedVoices.length > 0,
      });
    } catch {
      // Non-fatal
    }
  }, [onboardingDismissed]);

  const loadQueue = useCallback(
    async (resetSession = false) => {
      try {
        const [nextStats, cards, tags] = await Promise.all([
          clairApi.getStudyStats(),
          clairApi.listDueFlashcards(undefined, 50, tagFilter || undefined),
          clairApi.listFlashcardTags(),
        ]);
        setStats(nextStats);
        setDueCards(cards);
        setAvailableTags(tags);
        if (tagFilter && !tags.includes(tagFilter)) {
          setTagFilter("");
        }
        if (resetSession) {
          setSessionInitialDue(cards.length);
          setSessionReviewed(0);
        }
        setRevealed(false);
        setPreview(null);
        setConfirmDeleteId(null);
        setError(null);
      } catch (err) {
        setError(parseCommandError(err).message);
      } finally {
        setLoading(false);
      }
    },
    [tagFilter],
  );

  useEffect(() => {
    void loadQueue(true);
  }, [loadQueue]);

  useEffect(() => {
    void loadOnboarding();
  }, [loadOnboarding]);

  useEffect(() => {
    const onFocus = () => {
      void loadOnboarding();
      void loadQueue(false);
    };
    window.addEventListener("focus", onFocus);

    const unlistenPromise = clairApi
      .onCardsChanged(() => {
        void loadQueue(false);
        void loadOnboarding();
      })
      .catch(() => () => {});

    return () => {
      window.removeEventListener("focus", onFocus);
      void unlistenPromise.then((unlisten) => unlisten());
    };
  }, [loadQueue, loadOnboarding]);

  const inPractice = practiceCards !== null && practiceIndex < practiceCards.length;
  const currentCard = inPractice ? practiceCards[practiceIndex] : (dueCards[0] ?? null);

  useEffect(() => {
    setConfirmDeleteId(null);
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
        setConfirmDeleteId(null);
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
      } catch (err) {
        setError(parseCommandError(err).message);
      } finally {
        setSubmitting(false);
      }
    },
    [currentCard, inPractice, loadQueue, onDueChanged, practiceCards, practiceIndex, submitting],
  );

  const handlePracticeAgain = async () => {
    const allCards = await clairApi.listFlashcards(undefined, undefined, tagFilter || undefined);
    if (allCards.length === 0) {
      void clairApi.openPopupWindow();
      return;
    }
    setPracticeCards(allCards.slice(0, 20));
    setPracticeIndex(0);
    setRevealed(false);
    setConfirmDeleteId(null);
  };

  const handleDeleteCurrent = async (card: Flashcard) => {
    if (confirmDeleteId !== card.id) {
      setConfirmDeleteId(card.id);
      return;
    }
    try {
      await clairApi.deleteFlashcard(card.id);
      setConfirmDeleteId(null);
      if (inPractice && practiceCards) {
        const next = practiceCards.filter((c) => c.id !== card.id);
        setPracticeCards(next.length > 0 ? next : null);
        setPracticeIndex((prev) => Math.min(prev, Math.max(0, next.length - 1)));
      }
      await loadQueue(false);
      onDueChanged();
    } catch (err) {
      setError(parseCommandError(err).message);
    }
  };

  const handleCardEdited = async (updated: Flashcard) => {
    setEditing(null);
    if (practiceCards) {
      setPracticeCards(practiceCards.map((c) => (c.id === updated.id ? updated : c)));
    }
    await loadQueue(false);
    onDueChanged();
  };

  const handleDismissOnboarding = () => {
    setOnboardingDismissed(true);
    try {
      window.localStorage.setItem(ONBOARDING_DISMISSED_KEY, "1");
    } catch {
      // Ignore storage errors
    }
  };

  // Anki-style keyboard shortcuts: Space/Enter to flip, 1/2/3/4 to rate (paused while editing)
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (editing) return;
      if (event.key === "Escape" && confirmDeleteId) {
        setConfirmDeleteId(null);
        return;
      }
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
  }, [currentCard, revealed, handleGrade, editing, confirmDeleteId]);

  const dueCount = tagFilter ? dueCards.length : (stats?.due_now ?? dueCards.length);
  const queueTotal = inPractice
    ? practiceCards.length
    : Math.max(sessionInitialDue, dueCount + sessionReviewed, 1);
  const queuePos = inPractice
    ? practiceIndex + 1
    : Math.min(sessionReviewed + 1, queueTotal);

  const hasFirstLookup =
    onboardingInfo.hasFirstLookup || (stats !== null && stats.total_cards > 0);
  const showOnboarding =
    !onboardingDismissed &&
    onboardingInfo.loaded &&
    (!onboardingInfo.hasApiKey || (stats !== null && stats.total_cards === 0 && !hasFirstLookup));

  return (
    <div className="flex min-h-full flex-col items-center justify-between gap-[20px] px-[40px] pt-[8px] pb-[28px]">
      <div className="flex w-full flex-col gap-[16px]">
        {/* Page Header */}
        <div className="flex w-full flex-wrap items-center justify-between gap-[12px]">
          <h1 className="text-[22px] font-bold leading-[28px] tracking-[-0.4px] text-[var(--clair-text-primary)]">
            Review
          </h1>

          <div className="flex flex-wrap items-center gap-[12px]">
            {availableTags.length > 0 && (
              <div className="relative h-[30px]">
                <select
                  value={tagFilter}
                  onChange={(e) => {
                    setPracticeCards(null);
                    setPracticeIndex(0);
                    setTagFilter(e.target.value);
                  }}
                  aria-label="Filter review queue by tag"
                  className="h-full appearance-none rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] pr-[26px] pl-[10px] text-[12px] leading-[16px] text-[var(--clair-text-primary)] transition-colors focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
                >
                  <option value="">All tags</option>
                  {availableTags.map((tag) => (
                    <option key={tag} value={tag}>
                      #{tag}
                    </option>
                  ))}
                </select>
                <ChevronDown className="pointer-events-none absolute top-1/2 right-[8px] size-[13px] -translate-y-1/2 text-[var(--clair-text-muted)]" />
              </div>
            )}

            <div className="flex items-center gap-[10px] text-[12px] leading-[18px] text-[var(--clair-text-muted)] tabular-nums">
              <span>{dueCount} due</span>
              {stats && stats.reviewed_today > 0 && (
                <span>{stats.reviewed_today} today</span>
              )}
              {stats && stats.streak_days > 0 && (
                <span>{stats.streak_days}d streak</span>
              )}
            </div>
          </div>
        </div>

        {showOnboarding && (
          <OnboardingCard
            hotkey={hotkey}
            ocrHotkey={ocrHotkey}
            hasApiKey={onboardingInfo.hasApiKey}
            hasFirstLookup={hasFirstLookup}
            hasExtras={onboardingInfo.hasExtras}
            onOpenPopup={() => void clairApi.openPopupWindow()}
            onNavigateTab={onNavigateTab}
            onDismiss={handleDismissOnboarding}
          />
        )}

        {error && (
          <div
            role="alert"
            className="rounded-[12px] border border-[var(--clair-border-rose)] bg-[var(--clair-bg-rose-soft)] px-[14px] py-[10px] text-[12px] text-[var(--clair-text-rose)]"
          >
            {error}
          </div>
        )}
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
          <div className="flex items-center justify-between gap-[12px] px-[24px] py-[12px]">
            <span className="text-[11px] font-medium leading-[15px] text-[var(--clair-text-muted)] tabular-nums">
              {queuePos} / {queueTotal} · {currentCard.source_lang.toUpperCase()}
              {inPractice ? " · Practice" : ""}
            </span>
            <div className="flex items-center gap-[6px]">
              <RegisterBadge register={currentCard.register} />
              <button
                type="button"
                onClick={() => setEditing(currentCard)}
                title="Edit card"
                aria-label="Edit card"
                className="inline-flex size-[26px] items-center justify-center rounded-[7px] text-[var(--clair-text-muted)] transition-colors hover:bg-[var(--clair-bg-subtle)] hover:text-[var(--clair-text-primary)]"
              >
                <Pencil className="size-[13px]" />
              </button>
              {confirmDeleteId === currentCard.id ? (
                <button
                  type="button"
                  onClick={() => void handleDeleteCurrent(currentCard)}
                  className="inline-flex h-[26px] items-center justify-center rounded-[7px] bg-[var(--clair-bg-rose-soft)] px-[8px] text-[11px] font-semibold text-[var(--clair-text-rose)] transition-colors hover:brightness-95"
                >
                  Confirm delete
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => void handleDeleteCurrent(currentCard)}
                  title="Delete card"
                  aria-label="Delete card"
                  className="inline-flex size-[26px] items-center justify-center rounded-[7px] text-[var(--clair-text-muted)] transition-colors hover:bg-[var(--clair-bg-rose-soft)] hover:text-[var(--clair-text-rose)]"
                >
                  <Trash2 className="size-[13px]" />
                </button>
              )}
            </div>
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

            {currentCard.tags && currentCard.tags.length > 0 && (
              <div className="flex flex-wrap items-center justify-center gap-[6px]">
                {currentCard.tags.map((tag) => (
                  <span
                    key={tag}
                    className="rounded-[6px] bg-[var(--clair-bg-subtle)] px-[7px] py-[2px] text-[10.5px] font-medium leading-[14px] text-[var(--clair-text-secondary)]"
                  >
                    #{tag}
                  </span>
                ))}
              </div>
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
            {tagFilter ? `No due cards tagged #${tagFilter}` : "All caught up"}
          </h2>
          <p className="max-w-[380px] text-[13px] leading-[20px] text-[var(--clair-text-secondary)]">
            {tagFilter
              ? "Switch back to all tags or practice this tag below."
              : `Highlight text anywhere and press ${hotkey} to capture new expressions.`}
          </p>
          <div className="mt-[2px] flex items-center gap-[8px]">
            {tagFilter && (
              <button
                type="button"
                onClick={() => setTagFilter("")}
                className="inline-flex items-center justify-center rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-primary)] transition-colors hover:bg-[var(--clair-bg-subtle)]"
              >
                Show all tags
              </button>
            )}
            <button
              type="button"
              onClick={() => void handlePracticeAgain()}
              className="inline-flex items-center justify-center rounded-[8px] bg-[var(--clair-bg-brand-solid)] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)]"
            >
              {stats && stats.total_cards > 0 ? "Review again" : "Open Lookup Popup"}
            </button>
          </div>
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

      {editing && (
        <EditCardModal
          card={editing}
          availableTags={availableTags}
          onClose={() => setEditing(null)}
          onSaved={(updated) => void handleCardEdited(updated)}
        />
      )}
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
