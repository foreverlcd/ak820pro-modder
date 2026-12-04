import type { Config } from "tailwindcss";

/**
 * Design tokens for the AK820 Pro control app.
 *
 * Every colour, radius, shadow and font family resolves to a CSS variable
 * defined per theme in `src/index.css` (`<html data-theme="plasma|panel|ambar">`).
 * Components only use these utilities, so switching themes never forks a
 * component: layout and behaviour stay identical, only the tokens change.
 */
const v = (name: string) => `rgb(var(--${name}) / <alpha-value>)`;

export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        surface: {
          base: v("surface-base"),
          surface: v("surface-surface"),
          elevated: v("surface-elevated"),
          raised: v("surface-raised"),
          overlay: v("surface-overlay"),
        },
        fg: { 0: v("fg-0"), 1: v("fg-1"), 2: v("fg-2"), 3: v("fg-3"), 4: v("fg-4") },
        line: { subtle: v("line-subtle"), DEFAULT: v("line-default"), strong: v("line-strong") },
        accent: {
          50: v("accent-50"),
          100: v("accent-100"),
          200: v("accent-200"),
          300: v("accent-300"),
          400: v("accent-400"),
          500: v("accent-500"),
          600: v("accent-600"),
          700: v("accent-700"),
          800: v("accent-800"),
          900: v("accent-900"),
          glow: "rgb(var(--accent-500) / 0.14)",
          ring: "rgb(var(--accent-500) / 0.45)",
          fg: v("accent-fg"),
        },
        good: { DEFAULT: v("good"), soft: "rgb(var(--good) / 0.14)" },
        warn: { DEFAULT: v("warn"), soft: "rgb(var(--warn) / 0.14)" },
        bad: { DEFAULT: v("bad"), soft: "rgb(var(--bad) / 0.14)" },
      },
      fontFamily: {
        sans: ["var(--font-sans)"],
        mono: ["var(--font-mono)"],
        display: ["var(--font-display)"],
        readout: ["var(--font-readout)"],
      },
      fontSize: {
        "2xs": ["11px", { lineHeight: "1.35", letterSpacing: "0.04em" }],
        xs: ["12px", { lineHeight: "1.45", letterSpacing: "0.01em" }],
        sm: ["13.5px", { lineHeight: "1.55" }],
        base: ["14.5px", { lineHeight: "1.6" }],
        lg: ["16px", { lineHeight: "1.5", letterSpacing: "-0.005em" }],
        xl: ["19px", { lineHeight: "1.4", letterSpacing: "-0.012em" }],
        "2xl": ["24px", { lineHeight: "1.25", letterSpacing: "-0.018em" }],
        "3xl": ["var(--title-size)", { lineHeight: "1.15", letterSpacing: "var(--title-tracking)" }],
      },
      letterSpacing: {
        kicker: "0.08em",
      },
      borderRadius: {
        sm: "var(--radius-sm)",
        DEFAULT: "var(--radius)",
        md: "var(--radius-md)",
        lg: "var(--radius-lg)",
        xl: "var(--radius-lg)",
      },
      boxShadow: {
        card: "var(--shadow-card)",
        raised: "var(--shadow-raised)",
        glow: "0 0 0 1px rgb(var(--accent-500) / 0.45)",
        press: "inset 0 1px 1px rgb(0 0 0 / 0.25)",
      },
      transitionTimingFunction: {
        spring: "cubic-bezier(0.34, 1.56, 0.64, 1)",
      },
    },
  },
  plugins: [],
} satisfies Config;
