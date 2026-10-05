import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { parse } from "yaml";

const conf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const ci = parse(readFileSync(".github/workflows/ci.yml", "utf8"));
const runners: string[] = ci.jobs.test.strategy.matrix.os;

// Partial coverage of TC-NFR-050: config only. Runs on real macOS 13/12 and Ubuntu 20.04 need CI after push.
describe("NFR-PORT-01_TC-NFR-050_min_os_versions (partial: config checks)", () => {
  it("sets macOS minimum system version to 13.0", () => {
    expect(conf.bundle.macOS.minimumSystemVersion).toBe("13.0");
  });

  it("ci matrix includes windows-latest and ubuntu-22.04", () => {
    expect(runners).toEqual(expect.arrayContaining(["windows-latest", "ubuntu-22.04"]));
  });

  it("ci matrix has a macOS runner of version 13 or newer", () => {
    const versions = runners.flatMap((r) => r.match(/^macos-(\d+)/)?.[1] ?? []).map(Number);
    expect(versions.length).toBeGreaterThan(0);
    expect(Math.min(...versions)).toBeGreaterThanOrEqual(13);
  });

  it("builds bundles for all three operating systems", () => {
    expect(conf.bundle.targets).toEqual(expect.arrayContaining(["nsis", "dmg", "deb"]));
  });
});
