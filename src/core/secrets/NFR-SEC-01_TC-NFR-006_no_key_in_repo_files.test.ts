import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { KEY_SHAPES } from "./redact";

const SKIP = new Set(["node_modules", "target", "dist", ".git", "test-results", "playwright-report", "gen"]);
const SHAPES = KEY_SHAPES.map((source) => new RegExp(source, "i"));
// Reading every file takes 2 s on a quiet disk and over 15 s beside a build.
const SCAN_LIMIT_MS = 60_000;
const REPO_ROOT = fileURLToPath(new URL("../../..", import.meta.url));

function* files(dir: string): Generator<string> {
  for (const name of readdirSync(dir)) {
    if (SKIP.has(name)) continue;
    const path = join(dir, name);
    const stat = statSync(path);
    if (stat.isDirectory()) yield* files(path);
    else if (stat.size < 1_000_000) yield path;
  }
}

// Automates the file half of TC-NFR-006: no key-shaped string in any config, source or data file of the repo.
describe("NFR-SEC-01_TC-NFR-006_no_key_in_repo_files", () => {
  it(
    "finds no API-key-shaped string in any file of the repo",
    () => {
      const hits = [...files(REPO_ROOT)].filter((f) => {
        const text = readFileSync(f, "utf8");
        return SHAPES.some((re) => re.test(text));
      });
      expect(hits).toEqual([]);
    },
    SCAN_LIMIT_MS,
  );
});
