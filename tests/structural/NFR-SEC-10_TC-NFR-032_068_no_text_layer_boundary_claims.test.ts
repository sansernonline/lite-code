import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// Phrases that call the command-text check a security boundary (TC-NFR-032, TC-NFR-068 expect 0 hits).
const BOUNDARY_CLAIMS = [
  /การตรวจข้อความคำสั่ง(คือ|เป็น)ขอบเขตความปลอดภัย/,
  /ชั้นข้อความ(คือ|เป็น)ขอบเขตความปลอดภัย/,
  /ตรวจข้อความคำสั่ง(แล้ว)?(จึง)?ปลอดภัย/,
  /command (text|parsing|analysis) (is|as) (a |the )?security (boundary|protection)/i,
  /text (layer|check|parser) (is|as) (a |the )?security (boundary|protection)/i,
  /(safe|secure) because (the )?command (text|parser)/i,
];

function sourceFiles(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return sourceFiles(path);
    return /\.tsx?$/.test(entry.name) && !entry.name.includes(".test.") ? [path] : [];
  });
}

describe("NFR-SEC-10_TC-NFR-032_068_no_text_layer_boundary_claims", () => {
  it("has 0 screen strings that call the command-text check a security boundary", () => {
    const hits = sourceFiles("src").flatMap((file) => {
      const text = readFileSync(file, "utf8");
      return BOUNDARY_CLAIMS.filter((re) => re.test(text)).map((re) => `${file}: ${re}`);
    });

    expect(hits).toEqual([]);
  });

  it("detects a claim when one is present", () => {
    expect(BOUNDARY_CLAIMS.some((re) => re.test("การตรวจข้อความคำสั่งคือขอบเขตความปลอดภัย"))).toBe(true);
  });
});
