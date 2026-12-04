// Run with `pnpm test` (Node's built-in runner; Node strips the types).
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_THEME,
  LEGACY_STORAGE_KEY,
  STORAGE_KEY,
  THEMES,
  loadTheme,
  parseTheme,
  saveTheme,
  type ThemeStorage,
} from "../../src/theme.ts";

function memoryStorage(initial: Record<string, string> = {}): ThemeStorage & { data: Map<string, string> } {
  const data = new Map(Object.entries(initial));
  return {
    data,
    getItem: (k) => data.get(k) ?? null,
    setItem: (k, v) => void data.set(k, v),
    removeItem: (k) => void data.delete(k),
  };
}

test("three themes, Plasma is the default", () => {
  assert.deepEqual(THEMES.map((t) => t.id), ["plasma", "panel", "ambar"]);
  assert.equal(DEFAULT_THEME, "plasma");
  assert.equal(loadTheme(memoryStorage()), "plasma");
  assert.equal(loadTheme(null), "plasma");
});

test("a saved theme survives a reload", () => {
  const storage = memoryStorage();
  saveTheme(storage, "ambar");
  assert.equal(storage.data.get(STORAGE_KEY), "ambar");
  assert.equal(loadTheme(storage), "ambar");
  saveTheme(storage, "panel");
  assert.equal(loadTheme(storage), "panel");
});

test("unknown or legacy values fall back to Plasma and the old key is dropped", () => {
  assert.equal(parseTheme("light"), "plasma");
  assert.equal(parseTheme(undefined), "plasma");
  assert.equal(parseTheme(42), "plasma");
  const storage = memoryStorage({ [LEGACY_STORAGE_KEY]: "light", [STORAGE_KEY]: "neon" });
  assert.equal(loadTheme(storage), "plasma");
  assert.equal(storage.data.has(LEGACY_STORAGE_KEY), false);
});

test("a throwing storage never breaks start-up", () => {
  const broken: ThemeStorage = {
    getItem: () => { throw new Error("denied"); },
    setItem: () => { throw new Error("denied"); },
    removeItem: () => { throw new Error("denied"); },
  };
  assert.equal(loadTheme(broken), "plasma");
  assert.doesNotThrow(() => saveTheme(broken, "panel"));
});
