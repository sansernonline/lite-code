import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { contrastRatio, passesAA, readTokens, TEXT_PAIRS, UI_PAIRS, type Pair } from "./contrast";

const hex = (digits: string) => `#${digits}`;
const css = readFileSync("src/styles/tokens.css", "utf8");
const themes = { light: readTokens(css, "light"), dark: readTokens(css, "dark") };
const ratios = (pairs: Pair[], theme: keyof typeof themes) =>
  pairs.map(([fg, bg]) => ({ pair: `${fg} on ${bg}`, ratio: contrastRatio(themes[theme][fg], themes[theme][bg]) }));

const failing = (theme: keyof typeof themes) => [
  ...ratios(TEXT_PAIRS, theme).filter((r) => !passesAA(r.ratio, "text")),
  ...ratios(UI_PAIRS, theme).filter((r) => !passesAA(r.ratio, "ui")),
];

describe("NFR-USE-04_TC-NFR-018_wcag_aa_both_themes", () => {
  it.each(["light", "dark"] as const)("every text and ui pair passes AA in %s", (theme) => {
    expect(failing(theme)).toEqual([]);
  });
});

describe("NFR-USE-04_TC-NFR-073_threshold_boundaries", () => {
  it("computes known ratios and treats 4.49 as fail, 4.5 as pass, 3 as pass for ui", () => {
    expect(contrastRatio(hex("000000"), hex("ffffff"))).toBeCloseTo(21, 5);
    expect(contrastRatio(hex("777777"), hex("ffffff"))).toBeCloseTo(4.48, 2);
    expect(passesAA(4.49, "text")).toBe(false);
    expect(passesAA(4.5, "text")).toBe(true);
    expect(passesAA(2.99, "ui")).toBe(false);
    expect(passesAA(3, "ui")).toBe(true);
  });

  it("lowest text pair of each theme still reaches 4.5:1", () => {
    const lowest = (theme: keyof typeof themes) =>
      ratios(TEXT_PAIRS, theme).reduce((a, b) => (b.ratio < a.ratio ? b : a));

    expect(passesAA(lowest("light").ratio, "text")).toBe(true);
    expect(passesAA(lowest("dark").ratio, "text")).toBe(true);
  });
});
