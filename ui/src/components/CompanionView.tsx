import { useCallback, useEffect, useState } from "react";
import { BookMarked, GraduationCap, History, Settings } from "lucide-react";

import { clairApi, type CompanionTab } from "../lib/api";
import { useTheme } from "../lib/theme";
import { BrandLogoLockup } from "./BrandMark";
import { DeckTab } from "./DeckTab";
import { HistoryTab } from "./HistoryTab";
import { ReviewTab } from "./ReviewTab";
import { SettingsTab } from "./SettingsTab";

const NAV_ITEMS: { id: CompanionTab; label: string; icon: typeof GraduationCap }[] = [
  { id: "review", label: "Review", icon: GraduationCap },
  { id: "deck", label: "Deck", icon: BookMarked },
  { id: "history", label: "History", icon: History },
  { id: "settings", label: "Settings", icon: Settings },
];

export function CompanionView() {
  const [activeTab, setActiveTab] = useState<CompanionTab>("review");
  const [dueCount, setDueCount] = useState<number>(0);
  const [hotkey, setHotkey] = useState<string>("Ctrl+Alt+T");
  const { theme, toggleTheme } = useTheme();

  const refreshChrome = useCallback(async () => {
    try {
      const [stats, settings] = await Promise.all([
        clairApi.getStudyStats(),
        clairApi.getSettings(),
      ]);
      setDueCount(stats.due_now);
      setHotkey(settings.hotkey || "Ctrl+Alt+T");
    } catch {
      // Non-fatal on initial mount
    }
  }, []);

  useEffect(() => {
    void refreshChrome();
  }, [refreshChrome, activeTab]);

  useEffect(() => {
    const unlistenNavPromise = clairApi
      .onNavigateTab((tab) => {
        setActiveTab(tab);
      })
      .catch(() => () => {});

    const unlistenCardsPromise = clairApi
      .onCardsChanged(() => {
        void refreshChrome();
      })
      .catch(() => () => {});

    const onFocus = () => {
      void refreshChrome();
    };
    window.addEventListener("focus", onFocus);

    return () => {
      window.removeEventListener("focus", onFocus);
      void unlistenNavPromise.then((unlisten) => unlisten());
      void unlistenCardsPromise.then((unlisten) => unlisten());
    };
  }, [refreshChrome]);

  return (
    <div className="flex h-screen overflow-hidden bg-[var(--clair-bg-canvas)] text-[var(--clair-text-primary)]">
      {/* Left Sidebar Rail (216px matching Figma) */}
      <aside className="flex w-[216px] shrink-0 flex-col justify-between border-r border-[var(--clair-border-default)] bg-[var(--clair-bg-sidebar)] px-[14px] pt-[20px] pb-[16px]">
        <div className="flex flex-col gap-[24px]">
          <div className="pl-[8px]">
            <BrandLogoLockup variant="full" />
          </div>

          <nav className="flex flex-col gap-[4px]" aria-label="Main navigation">
            {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
              const active = activeTab === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => setActiveTab(id)}
                  className={`flex w-full items-center justify-between rounded-[12px] px-[10px] py-[8px] text-left transition-colors ${
                    active
                      ? "bg-[var(--clair-bg-brand-soft)] text-[var(--clair-text-brand)]"
                      : "text-[var(--clair-text-secondary)] hover:bg-[var(--clair-bg-subtle)]/60 hover:text-[var(--clair-text-primary)]"
                  }`}
                >
                  <span className="flex items-center gap-[10px]">
                    <Icon className="size-[16px] shrink-0" />
                    <span className="text-[13px] font-semibold leading-[18px] tracking-[-0.1px]">
                      {label}
                    </span>
                  </span>
                  {id === "review" && dueCount > 0 && (
                    <span
                      className={`text-[10px] font-medium leading-[14px] ${
                        active
                          ? "text-[var(--clair-text-brand)]"
                          : "text-[var(--clair-text-muted)]"
                      }`}
                    >
                      {dueCount}
                    </span>
                  )}
                </button>
              );
            })}
          </nav>
        </div>

        {/* Sidebar Footer — Theme Toggle matching Figma */}
        <div className="flex flex-col items-center justify-center border-t border-[var(--clair-border-subtle)] px-[6px] pt-[12px]">
          <button
            type="button"
            onClick={toggleTheme}
            className="inline-flex items-center gap-[6px] rounded-[6px] bg-[var(--clair-bg-subtle)] px-[8px] py-[4px] transition-colors hover:bg-[var(--clair-bg-subtle-hover)]"
          >
            <span className="text-[9.5px] font-medium leading-[12px] tracking-[0.3px] text-[var(--clair-text-secondary)]">
              {theme === "dark" ? "Switch to Light" : "Switch to Dark"}
            </span>
            <span
              aria-hidden="true"
              className="size-[6px] shrink-0 rounded-full"
              style={{
                backgroundColor:
                  theme === "dark" ? "var(--clair-bg-saffron-solid)" : "var(--clair-bg-brand-solid)",
              }}
            />
          </button>
        </div>
      </aside>

      {/* Main Content Area */}
      <main className="flex-1 overflow-y-auto bg-[var(--clair-bg-canvas)]">
        {activeTab === "review" && (
          <ReviewTab hotkey={hotkey} onDueChanged={refreshChrome} />
        )}
        {activeTab === "deck" && <DeckTab onCardsChanged={refreshChrome} />}
        {activeTab === "history" && <HistoryTab onCardSaved={refreshChrome} />}
        {activeTab === "settings" && <SettingsTab onSettingsSaved={refreshChrome} />}
      </main>
    </div>
  );
}
