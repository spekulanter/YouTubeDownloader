import { useEffect, useState } from "react";

type Theme = "light" | "dark";
const THEME_KEY = "streamforge.theme.v1";

/** Dark until the person chooses light. */
export function themeFrom(saved: string | null): Theme {
  return saved === "light" ? "light" : "dark";
}

function loadTheme(): Theme {
  try {
    return themeFrom(localStorage.getItem(THEME_KEY));
  } catch {
    return themeFrom(null);
  }
}

export function initializeTheme() {
  document.documentElement.dataset.theme = loadTheme();
}

export function useTheme() {
  const [theme, setTheme] = useState(loadTheme);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  function toggleTheme() {
    const next = theme === "dark" ? "light" : "dark";
    setTheme(next);
    try {
      localStorage.setItem(THEME_KEY, next);
    } catch {
      // The switch still works if persistent storage is unavailable.
    }
  }

  return { theme, toggleTheme };
}
