import { describe, expect, it } from "vitest";
import { findHardcodedColors } from "./check-hardcoded-colors.mjs";

const BAD = "scripts/fixtures/bad";
const flagged = (file: string) => findHardcodedColors([`${BAD}/${file}`]).length;

describe("NFR-PORT-01_hardcoded_colors_checker", () => {
  it.each([
    "named-property.css",
    "named-in-shorthand.css",
    "file.scss",
    "quoted-name.tsx",
    "arbitrary-name.tsx",
    "arbitrary-hex.tsx",
    "inline.html",
  ])("reports %s", (file) => {
    expect(flagged(file)).toBe(1);
  });

  it("reports hex, rgb and hsl", () => {
    expect(findHardcodedColors([`${BAD}/classic.css`]).map((h) => h.match)).toEqual([
      "#fff",
      "rgb(1,2,3)",
      "hsl(0 0% 0%)",
    ]);
  });

  it("reports oklch, hwb, lab and color-mix", () => {
    expect(findHardcodedColors([`${BAD}/modern.css`])).toHaveLength(4);
  });

  it("passes variables, rgb(var()) and names inside identifiers", () => {
    expect(findHardcodedColors(["scripts/fixtures/good"])).toEqual([]);
  });

  it("exempts only the exact path src/styles/tokens.css", () => {
    const hits = findHardcodedColors(["src"], "scripts/fixtures/exempt");
    expect(hits.map((h) => h.file.replaceAll("\\", "/"))).toEqual(["scripts/fixtures/exempt/src/other/tokens.css"]);
  });

  it("scans index.html", () => {
    expect(findHardcodedColors(["index.html"])).toEqual([]);
  });
});
