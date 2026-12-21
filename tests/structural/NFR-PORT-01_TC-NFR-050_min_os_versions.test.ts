import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { parse } from "yaml";

const conf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const ci = parse(readFileSync(".github/workflows/ci.yml", "utf8"));
const runners: string[] = ci.jobs.test.strategy.matrix.os;

// Partial coverage of TC-NFR-050: config only, Windows only for now (D128, owner 2026-12-21).
// macOS 13 and Ubuntu 22.04 are deferred; restore their checks when they return to the matrix.
describe("NFR-PORT-01_TC-NFR-050_min_os_versions (partial: config checks, Windows only)", () => {
  it("ci runs on every event and its matrix includes windows-latest", () => {
    expect(ci.jobs.test.if).toBeUndefined();
    expect(runners).toContain("windows-latest");
  });

  it("builds the Windows installer (NSIS)", () => {
    expect(conf.bundle.targets).toContain("nsis");
  });

  it("keeps the macOS minimum at 13.0 for when macOS returns", () => {
    expect(conf.bundle.macOS.minimumSystemVersion).toBe("13.0");
  });
});
