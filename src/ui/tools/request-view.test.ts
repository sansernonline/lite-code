import { describe, expect, it } from "vitest";
import type { PendingRequest } from "../../core/tools/commands";
import { batchApprovable, pendingSummary } from "../../core/status/pending";
import {
  adviceLines,
  argEntries,
  decisionOf,
  effectOf,
  levelOf,
  scopesOf,
  visible,
  toolLabel,
  quotedTitle,
} from "./request-view";

const request = (patch: Partial<PendingRequest> = {}): PendingRequest => ({
  pendingId: "p1",
  conversationId: "c1",
  runId: "r1",
  callId: "call1",
  toolKey: "builtin:fs_read",
  args: { path: "a.txt" },
  title: "t",
  target: "C:\\a.txt",
  outside: false,
  advice: null,
  asksEveryTime: false,
  risk: 0,
  waitingSince: 1,
  ...patch,
});

describe("FR-BRAIN-09_17_FR-EXEC-05_TC-BRAIN-012_021 what Mini Brain did to a request", () => {
  it("says nothing without a raise, a failure or the brake", () => {
    expect(adviceLines(request())).toEqual([]);
    expect(adviceLines(request({ advice: { kind: "no_concern" } }))).toEqual([]);
  });

  it("names the danger", () => {
    const [line] = adviceLines(request({ advice: { kind: "raised", concern: "deletes_data" } }));
    expect(line).toContain("เสี่ยงกว่าที่กฎอ่านได้: อาจลบหรือเขียนทับข้อมูล");
  });

  it("gives the reason of a failure in words that fit a command", () => {
    const line = (reason: "timeout" | "cancelled") => adviceLines(request({ advice: { kind: "failed", reason } }))[0];
    expect(line("timeout")).toMatch(/เสี่ยงสูงสุด.*ไม่ตอบทันเวลา/);
    expect(line("cancelled")).not.toContain("ข้อความ");
  });

  it("offers no lasting yes for what it held", () => {
    const once = (patch: Partial<PendingRequest>) => scopesOf(request({ risk: 1, ...patch })).isOnceOnly;
    expect(once({ advice: { kind: "raised", concern: "deletes_data" } })).toBe(true);
    expect(once({ asksEveryTime: true })).toBe(true);
    expect(once({ advice: { kind: "no_concern" } })).toBe(false);
  });

  it("gives the reason of the brake", () => {
    expect(adviceLines(request({ asksEveryTime: true }))[0]).toMatch(/3 ครั้งติดกัน.*ถามทุกครั้ง/);
  });
});

describe("TC-TOOL-007 what is shown before a decision", () => {
  it("spells out hidden and direction characters and keeps lines and Thai", () => {
    expect(visible("ก\u202Eข\u200B\r\n\tค\u00AD")).toBe("ก\\u{202E}ข\\u{200B}\\u{000D}\n\tค\\u{00AD}");
  });

  it("shows every argument in full", () => {
    const long = "x".repeat(5000);

    const shown = argEntries({ path: "a\u2066", content: `1\n${long}`, timeoutSeconds: 5 });

    expect(shown).toEqual([
      ["path", "a\\u{2066}"],
      ["content", `1\n${long}`],
      ["timeoutSeconds", "5"],
    ]);
  });
});

describe("FR-STAT-08 the batch takes only risk level 1", () => {
  it("counts every request and batches only reads of level 1 with nothing from outside", () => {
    const all = [
      request(),
      request({ pendingId: "p2", risk: 1 }),
      request({ pendingId: "p3", toolKey: "builtin:shell" }),
      request({ pendingId: "p4", toolKey: "builtin:web", risk: null }),
      request({ pendingId: "p5", outside: true }),
    ].map(decisionOf);

    expect(pendingSummary(all).count).toBe(5);
    expect(batchApprovable(all).map((p) => p.id)).toEqual(["p1"]);
  });

  it("names levels 1 to 4 as core counts them from 0", () => {
    expect([0, 1, 2, 3, null].map((risk) => levelOf(request({ risk })))).toEqual([1, 2, 3, 4, 2]);
  });
});

describe("TC-TOOL-019 which choices a request has", () => {
  it("refuses a lasting permission for a tool that writes or runs", () => {
    const always = (toolKey: string) => scopesOf(request({ toolKey })).canAlways;

    expect(["fs_write", "shell", "code", "fs_read", "web"].map((t) => always(`builtin:${t}`))).toEqual([
      false,
      false,
      false,
      true,
      true,
    ]);
  });

  it("offers nothing that lasts from level 3 up", () => {
    expect(scopesOf(request({ risk: 2 })).isHard).toBe(true);
    expect(scopesOf(request({ risk: 1 })).isHard).toBe(false);
  });

  it("offers this call only after outside content", () => {
    expect(scopesOf(request({ outside: true })).isOnceOnly).toBe(true);
  });
});

describe("FR-TOOL-06_nothing_blank_hides_what_will_run", () => {
  it("spells out unusual spaces and blank letters", () => {
    expect(visible("a\u00A0b\u3164c\u2800d\uFE0Fe")).toBe("a\\u{00A0}b\\u{3164}c\\u{2800}d\\u{FE0F}e");
  });

  it("folds a long run of blanks into its count", () => {
    const text = `echo ok${"\u00A0".repeat(100)}${" ".repeat(20)}x`;

    expect(visible(text)).toBe("echo ok[เว้นว่าง 120 ตัว \\u{00A0}]x");
  });

  it("folds many empty lines too, and leaves ordinary text as it is", () => {
    expect(visible(`a${"\n".repeat(50)}b`)).toBe("a[เว้นว่าง 50 ตัว]b");
    expect(visible("  ก้าวหน้า\n\tx")).toBe("  ก้าวหน้า\n\tx");
  });
});

describe("FR-TOOL-06_text_a_model_chose_cannot_hide_or_break_a_screen", () => {
  it("spells out every character that shows as nothing", () => {
    expect(visible("a\u2065b\uFFF0c\u{E0FFF}d\u{E0001}")).toBe("a\\u{2065}b\\u{FFF0}c\\u{E0FFF}d\\u{E0001}");
  });

  it.each(["__proto__", "constructor", "toString"])("labels a tool called %s by its name", (name) => {
    expect(toolLabel(name)).toBe(name);
  });
});

describe("14d a chat title between our quotes", () => {
  it("replaces every quote mark, shows hidden characters and is cut", () => {
    const shown = quotedTitle(`งาน” หรือ "ก" «ข» „ค“ \u202E${"ย".repeat(40)}`);

    expect(shown).not.toMatch(/["“”„‟«»\u202E]/);
    expect(Array.from(shown)).toHaveLength(31);
    expect(shown.endsWith("…")).toBe(true);
  });
});

describe("FR-EASE-06_TC-EASE-007 what allowing a request does", () => {
  const says = (toolKey: string, target: string) => effectOf(request({ toolKey: `builtin:${toolKey}`, target }));

  it.each([
    ["C:\\work\\รายงาน.txt", "จะเขียนไฟล์ “รายงาน.txt” ในโฟลเดอร์ C:\\work ถ้า"],
    ["/home/a/x\\y.txt", "จะเขียนไฟล์ “x\\y.txt” ในโฟลเดอร์ /home/a ถ้า"],
    ["b.txt", "จะเขียนไฟล์ “b.txt” ถ้า"],
    // As core sends it: a hidden character is already written out, with a backslash of its own.
    ["C:\\work\\prod.config\\u{200B}", "จะเขียนไฟล์ “prod.config\\u{200B}” ในโฟลเดอร์ C:\\work ถ้า"],
    ["C:\\work\\a\\u{202E}txt.exe", "จะเขียนไฟล์ “a\\u{202E}txt.exe” ในโฟลเดอร์ C:\\work ถ้า"],
    ["C:\\work\\\\u{200B}a.txt", "จะเขียนไฟล์ “\\u{200B}a.txt” ในโฟลเดอร์ C:\\work ถ้า"],
  ])("names the file and the folder of %s, and the copy kept first", (target, words) => {
    expect(says("fs_write", target).startsWith(words)).toBe(true);
    expect(says("fs_write", target)).toContain("เก็บสำเนา");
  });

  it("shows hidden characters, and a file name cannot close our quotes", () => {
    const shown = says("fs_write", "C:\\wo\u202Erk\\a” ไม่แก้ไฟล์\u200B.txt");

    expect(shown).toContain("“a' ไม่แก้ไฟล์\\u{200B}.txt” ในโฟลเดอร์ C:\\wo\\u{202E}rk ");
  });

  it.each(["shell", "code"])("does not promise a copy before %s runs", (toolKey) => {
    expect(says(toolKey, "C:\\work")).toContain("แอปไม่ได้เก็บสำเนาไฟล์ไว้ก่อนรัน");
  });

  it.each(["fs_read", "fs_list", "fs_search"])("says %s changes no file", (toolKey) => {
    expect(says(toolKey, "C:\\work")).toMatch(/C:\\work .*ไม่แก้ไฟล์$/);
  });

  it("promises no way back", () => {
    const all = ["fs_write", "fs_read", "web", "shell", "code"].map((tool) => says(tool, "x")).join();

    expect(all).not.toMatch(/ย้อนกลับ|กู้คืน/);
  });
});
