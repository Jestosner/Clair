import { BookOpen, Sparkles } from "lucide-react";

import type { Explanation } from "../types/clair";
import { RegisterBadge, SpeakButton } from "./RegisterBadge";
import { RealClipsButton } from "./YouGlishPanel";

export function ExplanationCard({
  phrase,
  sourceLang,
  explanation,
  compact = false,
}: {
  phrase: string;
  sourceLang: string;
  explanation: Explanation;
  compact?: boolean;
}) {
  return (
    <div className="space-y-3.5">
      {/* Phrase header + Register + Audio + Real Video Clips */}
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h2
              className={`font-semibold tracking-tight text-slate-900 dark:text-slate-50 ${
                compact ? "text-base leading-snug" : "text-lg"
              }`}
            >
              {phrase}
            </h2>
            <RegisterBadge register={explanation.register} />
          </div>
        </div>
        <div className="flex flex-wrap items-center justify-end gap-1.5">
          <SpeakButton text={phrase} lang={sourceLang} compact={compact} />
          <RealClipsButton phrase={phrase} lang={sourceLang} compact={compact} />
        </div>
      </div>

      {/* 1. Contextual Meaning */}
      <div className="rounded-xl border border-indigo-100 bg-indigo-50/70 p-3 dark:border-indigo-900/70 dark:bg-indigo-950/35">
        <p className="text-sm font-medium leading-relaxed text-slate-900 dark:text-slate-100">
          {explanation.meaning}
        </p>

        {/* 2. Literal Translation (crucial for French idioms) */}
        {explanation.literal_translation && (
          <p className="mt-1.5 text-xs italic text-indigo-800/85 dark:text-indigo-200/85">
            Literally: “{explanation.literal_translation}”
          </p>
        )}
      </div>

      {/* 3. Idioms / Slang / Contractions Breakdown */}
      {explanation.idioms.length > 0 && (
        <section className="space-y-1.5">
          <h3 className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
            <Sparkles className="h-3.5 w-3.5 text-amber-500" />
            Idioms &amp; Expressions
          </h3>
          <div className="space-y-1.5">
            {explanation.idioms.map((idiom, idx) => (
              <div
                key={`${idiom.expression}-${idx}`}
                className="rounded-lg border border-amber-200/70 bg-amber-50/60 px-3 py-2 text-xs dark:border-amber-900/50 dark:bg-amber-950/25"
              >
                <div className="flex flex-wrap items-center justify-between gap-1.5">
                  <div className="font-semibold text-slate-900 dark:text-slate-100">
                    {idiom.expression}
                  </div>
                  <div className="flex flex-wrap items-center gap-1">
                    <SpeakButton text={idiom.expression} lang={sourceLang} compact />
                    <RealClipsButton phrase={idiom.expression} lang={sourceLang} compact />
                  </div>
                </div>
                <div className="mt-0.5 text-slate-700 dark:text-slate-300">
                  {idiom.meaning}
                </div>
                {idiom.literal && (
                  <div className="mt-0.5 italic text-slate-500 dark:text-slate-400">
                    Lit. “{idiom.literal}”
                  </div>
                )}
              </div>
            ))}
          </div>
        </section>
      )}

      {/* 4. Grammar & Nuance Notes */}
      {explanation.grammar_notes.length > 0 && (
        <section className="space-y-1.5">
          <h3 className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
            <BookOpen className="h-3.5 w-3.5 text-indigo-500" />
            Grammar &amp; Nuance
          </h3>
          <ul className="space-y-1 pl-4 text-xs leading-relaxed text-slate-700 list-disc dark:text-slate-300">
            {explanation.grammar_notes.map((note, idx) => (
              <li key={idx}>{note}</li>
            ))}
          </ul>
        </section>
      )}

      {/* 5. Example Sentences */}
      {explanation.examples.length > 0 && (
        <section className="space-y-1.5">
          <h3 className="text-[11px] font-semibold uppercase tracking-wider text-slate-500 dark:text-slate-400">
            In Conversation
          </h3>
          <div className="space-y-1.5">
            {explanation.examples.map((ex, idx) => (
              <div
                key={idx}
                className="flex items-start justify-between gap-2 rounded-lg border border-slate-200/80 bg-white px-3 py-2 text-xs dark:border-slate-800 dark:bg-slate-900"
              >
                <div className="min-w-0">
                  <p className="font-medium text-slate-900 dark:text-slate-100">{ex.source}</p>
                  <p className="mt-0.5 text-slate-500 dark:text-slate-400">{ex.translation}</p>
                </div>
                <SpeakButton text={ex.source} lang={sourceLang} compact />
              </div>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
