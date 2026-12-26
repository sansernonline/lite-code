/** D3: what core says names pages that exist. */
import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { PAGE_GROUPS } from "../shell/logic/nav";

const FILES = [
  "fs/messages.rs",
  "policy/messages.rs",
  "proc/messages.rs",
  "sandbox/common/messages.rs",
  "tools/messages.rs",
  "sandbox/windows/account.rs",
  "store/chat.rs",
];
const PAGES = PAGE_GROUPS.flatMap((g) => g.pages.map((p) => p.label));
// Comments may name anything; only the text people read counts.
const textOf = (file: string) => readFileSync(`src-tauri/src/${file}`, "utf8").replace(/^\s*\/\/.*$/gm, "");

describe.each(FILES)("D3 %s", (file) => {
  const text = textOf(file);

  it("names a page only as หน้า “name”, with a name the menu has", () => {
    const named = [...text.matchAll(/หน้า(?!ต่าง) ?“([^”]*)”/g)].map((m) => m[1]);

    expect(named.filter((name) => !PAGES.includes(name))).toEqual([]);
    expect(text.match(/(?<!ข้าง)หน้า(?!ต่าง| “).{0,30}/g)).toBeNull();
    expect(text.match(/ที่ (ไฟล์ที่อนุญาต|ภาพรวมความสามารถ|Execution Policy).*/g)).toBeNull();
  });

  it("has no raw backticks", () => {
    expect(text.match(/.*`.*/g)).toBeNull();
  });
});

const SCREEN_FILES = ["src/core", "src/ui"].flatMap((folder) =>
  readdirSync(folder, { recursive: true, encoding: "utf8" })
    .filter((name) => /\.tsx?$/.test(name) && !name.includes(".test."))
    .map((name) => `${folder}/${name}`),
);

describe("D3 what the screens say", () => {
  it("sends to a page only as หน้า “name”, with a name the menu has", () => {
    const wrong = SCREEN_FILES.flatMap((file) => {
      const text = readFileSync(file, "utf8").replace(/^\s*(\/\/|\*|\/\*).*$/gm, "");
      const loose = text.match(/(?:ที่|จาก|ใน|เปิด)หน้า(?!เว็บ|ต่าง|จอ| “).{0,20}/g) ?? [];
      const named = [...text.matchAll(/หน้า “([^”$]*)”/g)].map((m) => m[1]).filter((name) => !PAGES.includes(name));
      return [...loose, ...named].map((found) => `${file}: ${found}`);
    });

    expect(wrong).toEqual([]);
  });
});
