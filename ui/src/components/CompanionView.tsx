import { useEffect, useState } from "react";
import { BookMarked, GraduationCap, History, Settings } from "lucide-react";

import { clairApi } from "../lib/api";
import { DeckTab } from "./DeckTab";
import { HistoryTab } from "./HistoryTab";
import { ReviewTab } from "./ReviewTab";
import { SettingsTab } from "./SettingsTab";

type TabId = "review" | "deck" | "history" | "settings";

const NAV_ITEMS: { id: TabId; label: string; icon: typeof GraduationCap }[] = [
  { id: "review", label: "Review Studio", icon: GraduationCap },
  { id: "deck", label: "Flashcard Deck", icon: BookMarked },
  { id: "history", label: "Lookup History", icon: History },
  { id: "settings", label: "Settings", icon: Settings },
];

export function CompanionView() {
  const [activeTab, setActiveTab] = useState<TabId>("review");
  const [hotkey, setHotkey] = useState("Ctrl+Alt+T");

  useEffect(() => {
    void clairApi
      .getSettings()
      .then((s) => setHotkey(s.hotkey))
      .catch(() => {});
  }, [activeTab]);

  return (
    <div className="flex h-screen bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      {/* Left Sidebar Rail */}
      <aside className="flex w-56 shrink-0 flex-col border-r border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
        <div className="flex items-center gap-2.5 px-2 pb-6">
          <div className="flex h-8 w-8 items-center justify-center rounded-xl bg-gradient-to-br from-blue-900 to-indigo-600 text-sm font-bold text-amber-300 shadow-sm">
            C
          </div>
          <div>
            <div className="text-sm font-bold tracking-tight">Clair</div>
            <div className="text-[11px] text-slate-400">Language Studio</div>
          </div>
        </div>

        <nav className="flex-1 space-y-1">
          {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
            const active = activeTab === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => setActiveTab(id)}
                className={`flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-left text-xs font-semibold transition ${
                  active
                    ? "bg-indigo-50 text-indigo-700 dark:bg-indigo-950/70 dark:text-indigo-300"
                    : "text-slate-600 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800/70"
                }`}
              >
                <Icon className="h-4 w-4" />
                {label}
              </button>
            );
          })}
        </nav>

        <div className="rounded-xl border border-slate-200/80 bg-slate-50 p-3 text-[11px] text-slate-500 dark:border-slate-800 dark:bg-slate-950 dark:text-slate-400">
          <p className="font-semibold text-slate-700 dark:text-slate-200">Background Ready</p>
          <p className="mt-1 leading-relaxed">
            Closing this window keeps Clair in your system tray so{" "}
            <kbd className="rounded bg-white px-1 py-0.5 font-mono text-[10px] shadow-2xs dark:bg-slate-800">
              {hotkey}
            </kbd>{" "}
            works everywhere.
          </p>
        </div>
      </aside>

      {/* Main Content Area */}
      <main className="flex-1 overflow-y-auto p-6">
        <div className="mx-auto max-w-4xl">
          <header className="mb-6">
            <h1 className="text-xl font-bold tracking-tight">
              {NAV_ITEMS.find((item) => item.id === activeTab)?.label}
            </h1>
          </header>

          {activeTab === "review" && (
            <ReviewTab onGoToSettings={() => setActiveTab("settings")} />
          )}
          {activeTab === "deck" && <DeckTab />}
          {activeTab === "history" && <HistoryTab />}
          {activeTab === "settings" && <SettingsTab />}
        </div>
      </main>
    </div>
  );
}
