import type { ReactNode } from "react";
import { ArrowRight, BookOpen, CheckCircle2 } from "lucide-react";

import type { Explanation, SentenceCorrection } from "../types/clair";
import { RegisterBadge, SpeakButton } from "./RegisterBadge";
import { RealClipsButton } from "./RealClipsButton";

interface HighlightSpan {
  start: number;
  end: number;
}

function isWordChar(ch: string | undefined): boolean {
  if (!ch) return false;
  return /[\p{L}\p{N}_]/u.test(ch);
}

/** Finds non-overlapping ranges inside `text` matching each correction's `original` substring. */
function findCorrectionSpans(text: string, corrections: SentenceCorrection[]): HighlightSpan[] {
  const occupied: HighlightSpan[] = [];

  const overlaps = (start: number, end: number) =>
    occupied.some((s) => start < s.end && end > s.start);

  const findMatch = (needle: string, caseInsensitive: boolean): HighlightSpan | null => {
    const haystack = caseInsensitive ? text.toLowerCase() : text;
    const target = caseInsensitive ? needle.toLowerCase() : needle;
    const checkStartBoundary = isWordChar(needle[0]);
    const checkEndBoundary = isWordChar(needle[needle.length - 1]);

    let firstFallback: HighlightSpan | null = null;
    let from = 0;

    while (from <= haystack.length - target.length) {
      const idx = haystack.indexOf(target, from);
      if (idx === -1) break;
      const end = idx + target.length;
      if (!overlaps(idx, end)) {
        const leftOk = !checkStartBoundary || !isWordChar(text[idx - 1]);
        const rightOk = !checkEndBoundary || !isWordChar(text[end]);
        if (leftOk && rightOk) {
          return { start: idx, end };
        }
        if (!firstFallback) {
          firstFallback = { start: idx, end };
        }
      }
      from = idx + 1;
    }

    return firstFallback;
  };

  for (const correction of corrections) {
    const needle = correction.original.trim();
    if (!needle) continue;
    const match = findMatch(needle, false) ?? findMatch(needle, true);
    if (match) {
      occupied.push(match);
    }
  }

  return occupied.sort((a, b) => a.start - b.start);
}

function renderHighlightedSentence(text: string, spans: HighlightSpan[]): ReactNode[] {
  if (spans.length === 0) return [text];
  const nodes: ReactNode[] = [];
  let cursor = 0;

  spans.forEach((span, idx) => {
    if (span.start > cursor) {
      nodes.push(text.slice(cursor, span.start));
    }
    nodes.push(
      <mark
        key={idx}
        className="rounded-[4px] bg-[var(--clair-bg-rose-soft)] px-[2px] text-[var(--clair-text-rose)] underline decoration-[var(--clair-text-rose)]/75 decoration-wavy underline-offset-[3px]"
      >
        {text.slice(span.start, span.end)}
      </mark>,
    );
    cursor = span.end;
  });

  if (cursor < text.length) {
    nodes.push(text.slice(cursor));
  }
  return nodes;
}

function SentenceCorrectionsBlock({
  phrase,
  sourceLang,
  correctedSentence,
  corrections,
}: {
  phrase: string;
  sourceLang: string;
  correctedSentence: string | null;
  corrections: SentenceCorrection[];
}) {
  const spans = findCorrectionSpans(phrase, corrections);
  const showCorrectedBox =
    Boolean(correctedSentence) && correctedSentence!.trim() !== phrase.trim();

  return (
    <div className="flex flex-col gap-[8px] rounded-[10px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-canvas)] p-[10px]">
      {spans.length > 0 && (
        <div className="flex flex-col gap-[3px]">
          <span className="text-[10px] font-semibold tracking-[0.4px] text-[var(--clair-text-rose)] uppercase">
            Mistakes spotted
          </span>
          <p
            dir="auto"
            className="break-words text-[12px] leading-[19px] text-[var(--clair-text-primary)]"
          >
            {renderHighlightedSentence(phrase, spans)}
          </p>
        </div>
      )}

      {showCorrectedBox && (
        <div className="flex items-start justify-between gap-[8px] rounded-[8px] border border-[var(--clair-border-emerald)] bg-[var(--clair-bg-emerald-soft)] px-[10px] py-[7px]">
          <div className="flex min-w-0 flex-1 flex-col gap-[2px]">
            <span className="inline-flex items-center gap-[4px] text-[10px] font-semibold tracking-[0.4px] text-[var(--clair-text-emerald)] uppercase">
              <CheckCircle2 className="size-[11px] shrink-0" />
              Corrected
            </span>
            <p
              dir="auto"
              className="break-words text-[12px] font-medium leading-[18px] text-[var(--clair-text-primary)]"
            >
              {correctedSentence}
            </p>
          </div>
          <SpeakButton text={correctedSentence!} lang={sourceLang} size="sm" />
        </div>
      )}

      {corrections.length > 0 && (
        <div className="flex flex-col gap-[5px]">
          {corrections.map((c, idx) => (
            <div key={idx} className="flex flex-col gap-[1px] text-[11px] leading-[16px]">
              <div className="flex flex-wrap items-center gap-[5px]">
                <span
                  dir="auto"
                  className="rounded-[4px] bg-[var(--clair-bg-rose-soft)] px-[5px] py-[1px] font-medium text-[var(--clair-text-rose)] line-through decoration-[var(--clair-text-rose)]/70"
                >
                  {c.original}
                </span>
                <ArrowRight className="size-[11px] shrink-0 text-[var(--clair-text-muted)]" />
                <span
                  dir="auto"
                  className="rounded-[4px] bg-[var(--clair-bg-emerald-soft)] px-[5px] py-[1px] font-semibold text-[var(--clair-text-emerald)]"
                >
                  {c.corrected}
                </span>
              </div>
              {c.reason && (
                <p className="break-words pl-[2px] text-[var(--clair-text-secondary)]">
                  {c.reason}
                </p>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export function ExplanationCard({
  phrase,
  sourceLang,
  explanation,
  density = "full",
  expanded = true,
}: {
  phrase: string;
  sourceLang: string;
  explanation: Explanation;
  density?: "full" | "popup";
  expanded?: boolean;
}) {
  const isPopup = density === "popup";
  const corrections = explanation.corrections ?? [];
  const correctedSentence = explanation.corrected_sentence?.trim() || null;
  const hasCorrections =
    corrections.length > 0 || (Boolean(correctedSentence) && correctedSentence !== phrase.trim());

  const visibleIdioms =
    isPopup && !expanded ? explanation.idioms.slice(0, 1) : explanation.idioms;
  const visibleExamples =
    isPopup && !expanded ? explanation.examples.slice(0, 1) : explanation.examples;
  const showGrammar =
    (!isPopup || expanded) && (explanation.grammar_notes.length > 0 || hasCorrections);

  return (
    <div className={`flex w-full flex-col ${isPopup ? "gap-[14px]" : "gap-[18px]"}`}>
      {/* Phrase header + Register + Quiet Audio/Clips controls */}
      <div className="flex items-start justify-between gap-[10px]">
        <div className="flex min-w-0 flex-1 flex-wrap items-center gap-[8px]">
          <h2
            dir="auto"
            className={
              isPopup
                ? "break-words text-[19px] font-semibold leading-[25px] tracking-[-0.2px] text-[var(--clair-text-primary)]"
                : "font-display break-words text-[26px] font-bold leading-[32px] tracking-[0.3px] text-[var(--clair-text-primary)]"
            }
          >
            {phrase}
          </h2>
          <RegisterBadge register={explanation.register} />
        </div>
        <div className="flex shrink-0 items-center gap-[6px]">
          <SpeakButton text={phrase} lang={sourceLang} size="md" />
          <RealClipsButton
            phrase={phrase}
            lang={sourceLang}
            size="md"
            tone={isPopup ? "brand" : "subtle"}
            returnTo={isPopup ? "popup" : "main"}
          />
        </div>
      </div>

      {/* Meaning + Literal Translation with 3px Cobalt Accent Bar */}
      <div className="flex items-stretch gap-[12px]">
        <div className="w-[3px] shrink-0 rounded-full bg-[var(--clair-bg-brand-solid)]" />
        <div className="flex min-w-0 flex-1 flex-col gap-[4px] py-[1px]">
          <p className="break-words text-[14px] font-medium leading-[21px] text-[var(--clair-text-primary)]">
            {explanation.meaning}
          </p>
          {explanation.literal_translation && (
            <p className="break-words text-[14px] italic leading-[20px] text-[var(--clair-text-brand)]">
              Literally “{explanation.literal_translation}”
            </p>
          )}
        </div>
      </div>

      {/* Idioms / Expressions */}
      {visibleIdioms.length > 0 && (
        <>
          <div className="h-px w-full bg-[var(--clair-border-subtle)]" />
          <div className="flex flex-col gap-[10px]">
            {visibleIdioms.map((idiom, idx) => (
              <div key={`${idiom.expression}-${idx}`} className="flex flex-col gap-[5px]">
                <div className="flex flex-wrap items-center gap-[8px]">
                  <span className="size-[7px] shrink-0 rounded-full bg-[var(--clair-bg-saffron-solid)]" />
                  <span
                    dir="auto"
                    className="text-[13px] font-semibold leading-[18px] tracking-[-0.1px] text-[var(--clair-text-primary)]"
                  >
                    {idiom.expression}
                  </span>
                  <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-saffron)]">
                    · Idiom
                  </span>
                </div>
                <p className="break-words text-[12px] leading-[18px] text-[var(--clair-text-secondary)]">
                  {idiom.meaning}
                </p>
                {idiom.literal && (!isPopup || expanded) && (
                  <p className="break-words text-[13px] italic leading-[19px] text-[var(--clair-text-saffron)]">
                    Lit. “{idiom.literal}”
                  </p>
                )}
              </div>
            ))}
          </div>
        </>
      )}

      {/* Grammar & Nuance (with inline mistake highlights + corrected sentence) */}
      {showGrammar && (
        <>
          <div className="h-px w-full bg-[var(--clair-border-subtle)]" />
          <div className="flex flex-col gap-[8px]">
            <div className="flex items-center gap-[6px]">
              <BookOpen className="size-[13px] shrink-0 text-[var(--clair-text-brand)]" />
              <span className="text-[11px] font-semibold leading-[15px] tracking-[0.7px] text-[var(--clair-text-brand)] uppercase">
                GRAMMAR &amp; NUANCE
              </span>
            </div>

            {hasCorrections && (
              <SentenceCorrectionsBlock
                phrase={phrase}
                sourceLang={sourceLang}
                correctedSentence={correctedSentence}
                corrections={corrections}
              />
            )}

            {explanation.grammar_notes.length > 0 && (
              <div className="flex flex-col gap-[5px]">
                {explanation.grammar_notes.map((note, idx) => (
                  <p
                    key={idx}
                    className="break-words text-[12px] leading-[18px] text-[var(--clair-text-secondary)]"
                  >
                    • {note}
                  </p>
                ))}
              </div>
            )}
          </div>
        </>
      )}

      {/* Example Sentences */}
      {visibleExamples.length > 0 && (
        <>
          <div className="h-px w-full bg-[var(--clair-border-subtle)]" />
          <div className="flex flex-col gap-[10px]">
            {visibleExamples.map((ex, idx) => (
              <div key={idx} className="flex items-center justify-between gap-[12px]">
                <div className="flex min-w-0 flex-1 flex-col gap-[2px]">
                  <p
                    dir="auto"
                    className={
                      isPopup
                        ? "break-words text-[12px] leading-[18px] text-[var(--clair-text-primary)]"
                        : "break-words text-[13px] leading-[20px] text-[var(--clair-text-primary)]"
                    }
                  >
                    {ex.source}
                  </p>
                  <p
                    className={
                      isPopup
                        ? "break-words text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]"
                        : "break-words text-[12px] leading-[18px] text-[var(--clair-text-muted)]"
                    }
                  >
                    {ex.translation}
                  </p>
                </div>
                <SpeakButton text={ex.source} lang={sourceLang} size="sm" />
              </div>
            ))}
          </div>
        </>
      )}
    </div>
  );
}
