import type { ReactNode } from "react";

interface SectionCardProps {
  title: string;
  subtitle: string;
  headerAction?: ReactNode;
  children: ReactNode;
}

export function SectionCard({ title, subtitle, headerAction, children }: SectionCardProps) {
  return (
    <section className="flex flex-col gap-[14px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[22px] py-[18px] shadow-[var(--clair-shadow-card)]">
      <div
        className={
          headerAction
            ? "flex flex-wrap items-start justify-between gap-[12px] border-b border-[var(--clair-border-subtle)] pb-[12px]"
            : "border-b border-[var(--clair-border-subtle)] pb-[12px]"
        }
      >
        <div>
          <h2 className="text-[16px] font-bold leading-[22px] tracking-[-0.25px] text-[var(--clair-text-primary)]">
            {title}
          </h2>
          <p className="mt-[2px] text-[12px] leading-[17px] text-[var(--clair-text-muted)]">
            {subtitle}
          </p>
        </div>
        {headerAction}
      </div>
      {children}
    </section>
  );
}
