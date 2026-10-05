import type { Config } from "tailwindcss";

const v = (name: string) => `var(--${name})`;

export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    colors: {
      paper: v("paper"),
      surface: { DEFAULT: v("surface"), 2: v("surface-2"), 3: v("surface-3") },
      line: { DEFAULT: v("line"), soft: v("line-soft") },
      ink: { DEFAULT: v("ink"), 2: v("ink-2"), 3: v("ink-3") },
      accent: { DEFAULT: v("accent"), hi: v("accent-hi"), ink: v("accent-ink"), wash: v("accent-wash") },
      warm: { DEFAULT: v("warm"), wash: v("warm-wash") },
      signal: { DEFAULT: v("signal"), wash: v("signal-wash") },
      ok: { DEFAULT: v("ok"), wash: v("ok-wash") },
      transparent: "transparent",
      current: "currentColor",
    },
    borderRadius: { none: "0", sm: v("r-sm"), DEFAULT: v("r"), lg: v("r-lg"), pill: v("pill") },
    fontFamily: { display: [v("fd")], body: [v("fb")], mono: [v("fm")] },
  },
} satisfies Config;
