// NFR-MAINT-02: one provider format = one file of at most 300 lines.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

export const MAX_ADAPTER_LINES = 300;

export function oversizedAdapters(folder: string): string[] {
  return readdirSync(folder)
    .filter((name) => name.endsWith(".ts") && !name.endsWith(".test.ts"))
    .flatMap((name) => {
      const lines = readFileSync(join(folder, name), "utf8").replace(/\n$/, "").split("\n").length;
      return lines > MAX_ADAPTER_LINES ? [`${name}: ${lines} lines (max ${MAX_ADAPTER_LINES})`] : [];
    });
}
