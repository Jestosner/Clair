import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import {
  BookMarked,
  GraduationCap,
  History,
  Maximize2,
  Minimize2,
  Minus,
  Package,
  RefreshCw,
  Settings,
  X,
} from "lucide-react";

import { clairApi, type CompanionTab } from "../lib/api";
import { useTheme } from "../lib/theme";
import type { UpdateStatus } from "../types/clair";
import { BrandLogoLockup } from "./BrandMark";

const DeckTab = lazy(() => import("./DeckTab").then((m) => ({ default: m.DeckTab })));
const ExtrasTab = lazy(() => import("./ExtrasTab").then((m) => ({ default: m.ExtrasTab })));
const HistoryTab = lazy(() => import("./HistoryTab").then((m) => ({ default: m.HistoryTab })));
const ReviewTab = lazy(() => import("./ReviewTab").then((m) => ({ default: m.ReviewTab })));
const SettingsTab = lazy(() => import("./SettingsTab").then((m) => ({ default: m.SettingsTab })));
const UpdatesTab = lazy(() => import("./UpdatesTab").then((m) => ({ default: m.UpdatesTab })));

const NAV_ITEMS: { id: CompanionTab; label: string; icon: typeof GraduationCap }[] = [
  { id: "review", label: "Review", icon: GraduationCap },
  { id: "deck", label: "Deck", icon: BookMarked },
  { id: "history", label: "History", icon: History },
  { id: "extras", label: "Extras", icon: Package },
  { id: "settings", label: "Settings", icon: Settings },
  { id: "updates", label: "Updates", icon: RefreshCw },
];

function readInitialTab(): CompanionTab {
  const raw = new URLSearchParams(window.location.search).get("tab")?.toLowerCase();
  if (
    raw === "deck" ||
    raw === "history" ||
    raw === "extras" ||
    raw === "settings" ||
    raw === "updates"
  ) {
    return raw;
  }
  return "review";
}

export function CompanionView() {
  const [activeTab, setActiveTab] = useState<CompanionTab>(readInitialTab);
  const [dueCount, setDueCount] = useState<number>(0);
  const [hotkey, setHotkey] = useState<string>("Ctrl+Alt+T");
  const [ocrHotkey, setOcrHotkey] = useState<string>("Ctrl+Alt+O");
  const [maximized, setMaximized] = useState<boolean>(false);
  const [updateStatus, setUpdateStatus] = useState<UpdateStatus>({ status: "idle" });
  const { theme, toggleTheme } = useTheme();

  const refreshChrome = useCallback(async () => {
    try {
      const [stats, settings] = await Promise.all([
        clairApi.getStudyStats(),
        clairApi.getSettings(),
      ]);
      setDueCount(stats.due_now);
      setHotkey(settings.hotkey || "Ctrl+Alt+T");
      setOcrHotkey(settings.ocr_hotkey ?? "");
    } catch {
      // Non-fatal on initial mount
    }
  }, []);

  useEffect(() => {
    void refreshChrome();
  }, [refreshChrome, activeTab]);

  useEffect(() => {
    void clairApi
      .isCompanionMaximized()
      .then(setMaximized)
      .catch(() => {});

    void clairApi
      .getUpdateStatus()
      .then(setUpdateStatus)
      .catch(() => {});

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

    const unlistenUpdatePromise = clairApi
      .onUpdateStatus((status) => {
        setUpdateStatus(status);
      })
      .catch(() => () => {});

    const onResize = () => {
      void clairApi
        .isCompanionMaximized()
        .then(setMaximized)
        .catch(() => {});
    };

    const onFocus = () => {
      void refreshChrome();
    };
    window.addEventListener("focus", onFocus);
    window.addEventListener("resize", onResize);

    return () => {
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("resize", onResize);
      void unlistenNavPromise.then((unlisten) => unlisten());
      void unlistenCardsPromise.then((unlisten) => unlisten());
      void unlistenUpdatePromise.then((unlisten) => unlisten());
    };
  }, [refreshChrome]);

  const handleToggleMaximize = async () => {
    try {
      const next = await clairApi.toggleMaximizeCompanionWindow();
      setMaximized(next);
    } catch {
      // Ignore
    }
  };

  return (
    <div className={`h-screen w-screen bg-transparent ${maximized ? "p-0" : "p-[6px]"}`}>
      <div
        className={`flex h-full w-full overflow-hidden bg-[var(--clair-bg-canvas)] text-[var(--clair-text-primary)] ${
          maximized
            ? "rounded-none border-0"
            : "rounded-[16px] border border-[var(--clair-border-default)] shadow-[var(--clair-shadow-elevated)]"
        }`}
      >
        {/* Left Sidebar Rail (216px matching Figma) */}
        <aside className="flex w-[216px] shrink-0 flex-col justify-between border-r border-[var(--clair-border-default)] bg-[var(--clair-bg-sidebar)] px-[14px] pt-[20px] pb-[16px]">
          <div className="flex flex-col gap-[24px]">
            <div
              data-tauri-drag-region
              onDoubleClick={() => void handleToggleMaximize()}
              className="pl-[8px] select-none"
            >
              <div className="pointer-events-none">
                <BrandLogoLockup variant="full" />
              </div>
            </div>

            <nav className="flex flex-col gap-[4px]" aria-label="Main navigation">
              {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
                const active = activeTab === id;
                const updateLit =
                  id === "updates" &&
                  (updateStatus.status === "available" ||
                    updateStatus.status === "downloading" ||
                    updateStatus.status === "installing");
                return (
                  <button
                    key={id}
                    type="button"
                    aria-current={active ? "page" : undefined}
                    onClick={() => setActiveTab(id)}
                    className={`flex w-full items-center justify-between rounded-[12px] border px-[10px] py-[8px] text-left transition-colors ${
                      updateLit
                        ? "border-[var(--clair-border-saffron)] bg-[var(--clair-bg-saffron-soft)] text-[var(--clair-text-saffron)]"
                        : active
                          ? "border-transparent bg-[var(--clair-bg-brand-soft)] text-[var(--clair-text-brand)]"
                          : "border-transparent text-[var(--clair-text-secondary)] hover:bg-[var(--clair-bg-subtle)]/60 hover:text-[var(--clair-text-primary)]"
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
                    {updateLit && (
                      <span
                        aria-hidden="true"
                        className="size-[8px] shrink-0 rounded-full bg-[var(--clair-bg-saffron-solid)]"
                      />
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
                    theme === "dark"
                      ? "var(--clair-bg-saffron-solid)"
                      : "var(--clair-bg-brand-solid)",
                }}
              />
            </button>
          </div>
        </aside>

        {/* Main Content Column with Frameless Drag Strip + Window Controls */}
        <div className="relative flex min-w-0 flex-1 flex-col overflow-hidden bg-[var(--clair-bg-canvas)]">
          {/* Slim Draggable Window Bar */}
          <div
            data-tauri-drag-region
            onDoubleClick={() => void handleToggleMaximize()}
            className="flex h-[32px] shrink-0 items-center justify-end gap-[2px] px-[10px] select-none"
          >
            <button
              type="button"
              onClick={() => void clairApi.minimizeCompanionWindow()}
              title="Minimize"
              aria-label="Minimize window"
              className="inline-flex size-[24px] items-center justify-center rounded-[6px] text-[var(--clair-text-muted)] transition-colors hover:bg-[var(--clair-bg-subtle)] hover:text-[var(--clair-text-primary)]"
            >
              <Minus className="size-[13px]" />
            </button>
            <button
              type="button"
              onClick={() => void handleToggleMaximize()}
              title={maximized ? "Restore" : "Maximize"}
              aria-label={maximized ? "Restore window" : "Maximize window"}
              className="inline-flex size-[24px] items-center justify-center rounded-[6px] text-[var(--clair-text-muted)] transition-colors hover:bg-[var(--clair-bg-subtle)] hover:text-[var(--clair-text-primary)]"
            >
              {maximized ? (
                <Minimize2 className="size-[12px]" />
              ) : (
                <Maximize2 className="size-[12px]" />
              )}
            </button>
            <button
              type="button"
              onClick={() => void clairApi.hideCompanionWindow()}
              title="Close to system tray"
              aria-label="Close window to tray"
              className="inline-flex size-[24px] items-center justify-center rounded-[6px] text-[var(--clair-text-muted)] transition-colors hover:bg-[var(--clair-bg-rose-soft)] hover:text-[var(--clair-text-rose)]"
            >
              <X className="size-[13px]" />
            </button>
          </div>

          <main className="flex-1 overflow-y-auto">
            <Suspense
              fallback={
                <div className="px-[40px] py-[28px] text-[12px] text-[var(--clair-text-muted)]">
                  Loading…
                </div>
              }
            >
              {activeTab === "review" && (
                <ReviewTab
                  hotkey={hotkey}
                  ocrHotkey={ocrHotkey}
                  onDueChanged={refreshChrome}
                  onNavigateTab={setActiveTab}
                />
              )}
              {activeTab === "deck" && <DeckTab onCardsChanged={refreshChrome} />}
              {activeTab === "history" && <HistoryTab onCardSaved={refreshChrome} />}
              {activeTab === "extras" && <ExtrasTab />}
              {activeTab === "settings" && <SettingsTab onSettingsSaved={refreshChrome} />}
              {activeTab === "updates" && (
                <UpdatesTab
                  updateStatus={updateStatus}
                  onUpdateStatusChange={setUpdateStatus}
                />
              )}
            </Suspense>
          </main>
        </div>
      </div>
    </div>
  );
}
