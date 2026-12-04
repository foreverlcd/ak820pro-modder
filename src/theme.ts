/**
 * UI themes: "plasma" (default, KDE Breeze Dark with the Arch blue),
 * "panel" (instrument panel) and "ambar" (warm greys, amber accent).
 *
 * Source of truth is `<html data-theme="…">`; the CSS variables in
 * `src/index.css` cascade off it, so every component re-themes without
 * knowing which theme is active. The choice is kept in localStorage and
 * applied before React mounts (no flash of the wrong theme).
 *
 * The pure helpers take the storage as a parameter so they can be tested
 * without a browser (`tests/frontend/theme.test.ts`).
 */

export const THEMES = [
  { id: "plasma", label: "Plasma", description: "Integrado con KDE Plasma: grises Breeze y azul Arch." },
  { id: "panel", label: "Panel", description: "Panel de instrumentos: negro mate, lecturas digitales y LEDs." },
  { id: "ambar", label: "Ámbar", description: "Grises cálidos, acento ámbar y esquinas rectas." },
] as const;

export type ThemeId = (typeof THEMES)[number]["id"];

export const DEFAULT_THEME: ThemeId = "plasma";
export const STORAGE_KEY = "ak820:ui-theme";
/** Pre-3-theme key ("dark" | "light"); dropped on first load. */
export const LEGACY_STORAGE_KEY = "ak820:theme";
export const THEME_EVENT = "themechange";

export interface ThemeStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export function isThemeId(value: unknown): value is ThemeId {
  return THEMES.some((t) => t.id === value);
}

/** Anything unknown (including the old "dark"/"light") becomes the default. */
export function parseTheme(value: unknown): ThemeId {
  return isThemeId(value) ? value : DEFAULT_THEME;
}

export function loadTheme(storage: ThemeStorage | null | undefined): ThemeId {
  if (!storage) return DEFAULT_THEME;
  try {
    if (storage.getItem(LEGACY_STORAGE_KEY) !== null) storage.removeItem(LEGACY_STORAGE_KEY);
    return parseTheme(storage.getItem(STORAGE_KEY));
  } catch {
    return DEFAULT_THEME;
  }
}

export function saveTheme(storage: ThemeStorage | null | undefined, theme: ThemeId): void {
  if (!storage) return;
  try {
    storage.setItem(STORAGE_KEY, theme);
  } catch {
    /* storage full or unavailable: the theme still applies for this session */
  }
}

// ---- DOM side ---------------------------------------------------------------

function browserStorage(): ThemeStorage | null {
  return typeof window === "undefined" ? null : window.localStorage;
}

export function getTheme(): ThemeId {
  return parseTheme(document.documentElement.getAttribute("data-theme"));
}

/** Persist, apply and announce a theme; live, no reload. */
export function setTheme(theme: ThemeId) {
  saveTheme(browserStorage(), theme);
  document.documentElement.setAttribute("data-theme", theme);
  window.dispatchEvent(new CustomEvent<ThemeId>(THEME_EVENT, { detail: theme }));
}

/** Call from `main.tsx` before React mounts. */
export function bootstrapTheme() {
  document.documentElement.setAttribute("data-theme", loadTheme(browserStorage()));
}
