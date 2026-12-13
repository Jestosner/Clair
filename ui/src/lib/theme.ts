import { useCallback, useEffect, useState } from "react";

import { clairApi } from "./api";

export type ThemeMode = "light" | "dark";

const STORAGE_KEY = "clair:theme";

export function readStoredTheme(): ThemeMode {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    return raw === "dark" ? "dark" : "light";
  } catch {
    return "light";
  }
}

export function applyThemeToDom(theme: ThemeMode): void {
  const root = document.documentElement;
  if (theme === "dark") {
    root.classList.add("dark");
    root.style.colorScheme = "dark";
  } else {
    root.classList.remove("dark");
    root.style.colorScheme = "light";
  }
}

/** Call synchronously before React mounts to prevent any light/dark flash. */
export function initTheme(): ThemeMode {
  const initial = readStoredTheme();
  applyThemeToDom(initial);
  return initial;
}

export function useTheme(): {
  theme: ThemeMode;
  setTheme: (next: ThemeMode) => void;
  toggleTheme: () => void;
} {
  const [theme, setThemeState] = useState<ThemeMode>(() => readStoredTheme());

  useEffect(() => {
    applyThemeToDom(theme);
  }, [theme]);

  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === STORAGE_KEY) {
        const next: ThemeMode = event.newValue === "dark" ? "dark" : "light";
        applyThemeToDom(next);
        setThemeState(next);
      }
    };
    window.addEventListener("storage", onStorage);

    const unlistenPromise = clairApi
      .onThemeChanged((next) => {
        applyThemeToDom(next);
        setThemeState(next);
        try {
          window.localStorage.setItem(STORAGE_KEY, next);
        } catch {
          // Ignore storage quota errors
        }
      })
      .catch(() => () => {});

    return () => {
      window.removeEventListener("storage", onStorage);
      void unlistenPromise.then((unlisten) => unlisten());
    };
  }, []);

  const setTheme = useCallback((next: ThemeMode) => {
    applyThemeToDom(next);
    setThemeState(next);
    try {
      window.localStorage.setItem(STORAGE_KEY, next);
    } catch {
      // Ignore storage quota errors
    }
    void clairApi.broadcastTheme(next).catch(() => {});
  }, []);

  const toggleTheme = useCallback(() => {
    setTheme(theme === "dark" ? "light" : "dark");
  }, [theme, setTheme]);

  return { theme, setTheme, toggleTheme };
}
