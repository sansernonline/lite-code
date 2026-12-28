export type Pair = [fg: string, bg: string];
type Kind = "text" | "ui";

// Pairs the mockup (round 23) draws as text or icon on a surface; fills are the token the mockup puts under the text.
export const TEXT_PAIRS: Pair[] = [
  ...(["paper", "chrome", "surface", "surface-2", "surface-3"] as const).flatMap((bg): Pair[] => [
    ["ink", bg],
    ["ink-2", bg],
    ["ink-3", bg],
  ]),
  ["ink", "accent-wash"],
  ["ink", "c-warn-wash"],
  ["ink", "signal-wash"],
  ["accent-ink", "surface"],
  ["accent-ink", "surface-2"],
  ["c-warn-ink", "c-warn-wash"],
  ["c-ok-ink", "c-ok-wash"],
  ["signal-ink", "signal-wash"],
  ["signal-ink", "surface"],
  ["ok", "ok-wash"],
  ["c-info", "surface-2"],
  ["danger", "surface"],
  ["c-err-ink", "danger-wash"],
  ["k-on", "k-ink"],
  ["on-accent", "brand-a"],
  ["on-accent", "brand-b"],
  ["cnt-ink", "c-warn"],
  ...(["surface", "surface-2"] as const).flatMap((bg): Pair[] => [
    ["c-warn-ink", bg],
    ["c-ok-ink", bg],
    ["c-err-ink", bg],
  ]),
  ["on-pj", "pj-billing"],
  ["on-pj", "pj-mig"],
  ["on-pj", "pj-docs"],
];

export const UI_PAIRS: Pair[] = [
  ["accent", "surface"],
  ["signal", "surface"],
  ["ok", "surface-2"],
  ["c-info", "surface"],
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

/** The washes of the dark theme are see-through; they lie on a card. */
const washes = (block: string, surface: string) =>
  Object.fromEntries(
    [...block.matchAll(/--([a-z0-9-]+-wash):\s*rgba\((\d+),(\d+),(\d+),([\d.]+)\)/g)].map(
      ([, name, r, g, b, alpha]) => {
        const mix = [r, g, b].map((v, i) => {
          const under = parseInt(surface.slice(1 + i * 2, 3 + i * 2), 16);
          return Math.round(Number(v) * Number(alpha) + under * (1 - Number(alpha)));
        });
        return [name, `#${mix.map((v) => v.toString(16).padStart(2, "0")).join("")}`];
      },
    ),
  );

// Dark is :root[data-theme="dark"] laid over the light :root, as the browser cascades it.
export function readTokens(css: string, theme: "light" | "dark"): Record<string, string> {
  const light = declarations(css.match(/:root\s*\{[^}]*\}/)?.[0] ?? "");
  if (theme === "light") return light;
  const block = css.match(/:root\[data-theme="dark"\]\s*\{[^}]*\}/)?.[0] ?? "";
  const dark = declarations(block);
  return { ...light, ...dark, ...washes(block, dark.surface ?? light.surface) };
}
