import { mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { oversizedAdapters } from "./line-limit";

const ADAPTERS = fileURLToPath(new URL("../../../src/core/providers/adapters", import.meta.url));

describe("NFR-MAINT-02 adapter size", () => {
  it("NFR-MAINT-02_TC-NFR-021_every_adapter_file_is_within_300_lines", () => {
    expect(readdirSync(ADAPTERS)).toEqual(expect.arrayContaining(["openai-compat.ts", "anthropic.ts", "google.ts"]));
    expect(oversizedAdapters(ADAPTERS)).toEqual([]);
  });

  it("NFR-MAINT-02_TC-NFR-040_300_lines_pass_and_301_fail_with_name_and_count", () => {
    const folder = mkdtempSync(join(tmpdir(), "adapter-lines-"));
    writeFileSync(join(folder, "a.ts"), "//\n".repeat(300));
    writeFileSync(join(folder, "b.ts"), "//\n".repeat(301));

    const failures = oversizedAdapters(folder);
    rmSync(folder, { recursive: true });

    expect(failures).toEqual(["b.ts: 301 lines (max 300)"]);
  });
});
