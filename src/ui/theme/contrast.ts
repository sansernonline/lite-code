export type Pair = [fg: string, bg: string];
type Kind = "text" | "ui";

// Pairs the mockup (round 23) draws as text or icon on a surface; fills are the token the mockup puts under the text.
export const TEXT_PAIRS: Pair[] = [
  ...(["paper", "surface", "surface-2", "surface-3"] as const).flatMap((bg): Pair[] => [
    ["ink", bg],
    ["ink-2", bg],
    ["ink-3", bg],
  ]),
  ["accent-ink", "accent-wash"],
  ["warm", "warm-wash"],
  ["signal-ink", "signal-wash"],
  ["ok", "ok-wash"],
  ["on-accent", "btn-1"],
  ["on-accent", "btn-2"],
  ["on-accent-fill", "accent"],
  ["on-warm2", "warm"],
  ["on-warm", "warm"],
  ["on-ok", "ok"],
];

export const UI_PAIRS: Pair[] = [
  ["accent", "surface"],
  ["warm", "surface"],
  ["signal", "surface"],
  ["ok", "surface"],
];

const MIN_RATIO: Record<Kind, number> = { text: 4.5, ui: 3 };

export const passesAA = (ratio: number, kind: Kind) => ratio >= MIN_RATIO[kind];

const channel = (v: number) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);

function luminance(hex: string) {
  const [r, g, b] = [1, 3, 5].map((i) => channel(parseInt(hex.slice(i, i + 2), 16) / 255));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrastRatio(fg: string, bg: string) {
  const [hi, lo] = [luminance(fg), luminance(bg)].sort((a, b) => b - a);
  return (hi + 0.05) / (lo + 0.05);
}

const fullHex = (hex: string) => (hex.length === 4 ? `#${[...hex.slice(1)].map((c) => c + c).join("")}` : hex);

const declarations = (block: string) =>
  Object.fromEntries(
    [...block.matchAll(/--([a-z0-9-]+):\s*(#(?:[0-9a-fA-F]{6}|[0-9a-fA-F]{3}))\s*[;}]/g)].map((m) => [
      m[1],
      fullHex(m[2]),
    ]),
  );

// Dark is :root[data-theme="dark"] laid over the light :root, as the browser cascades it.
export function readTokens(css: string, theme: "light" | "dark"): Record<string, string> {
  const light = declarations(css.match(/:root\s*\{[^}]*\}/)?.[0] ?? "");
  if (theme === "light") return light;
  return { ...light, ...declarations(css.match(/:root\[data-theme="dark"\]\s*\{[^}]*\}/)?.[0] ?? "") };
}
