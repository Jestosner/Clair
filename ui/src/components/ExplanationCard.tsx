import { BookOpen } from "lucide-react";

import type { Explanation } from "../types/clair";
import { RegisterBadge, SpeakButton } from "./RegisterBadge";
import { RealClipsButton } from "./YouGlishPanel";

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
  const visibleIdioms =
    isPopup && !expanded ? explanation.idioms.slice(0, 1) : explanation.idioms;
  const visibleExamples =
    isPopup && !expanded ? explanation.examples.slice(0, 1) : explanation.examples;
  const showGrammar = (!isPopup || expanded) && explanation.grammar_notes.length > 0;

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

      {/* Grammar & Nuance */}
      {showGrammar && (
        <>
          <div className="h-px w-full bg-[var(--clair-border-subtle)]" />
          <div className="flex flex-col gap-[6px]">
            <div className="flex items-center gap-[6px]">
              <BookOpen className="size-[13px] shrink-0 text-[var(--clair-text-brand)]" />
              <span className="text-[11px] font-semibold leading-[15px] tracking-[0.7px] text-[var(--clair-text-brand)] uppercase">
                GRAMMAR &amp; NUANCE
              </span>
            </div>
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
