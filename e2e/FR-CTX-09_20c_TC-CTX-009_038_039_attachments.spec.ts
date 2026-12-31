import { expect, test, type Page } from "@playwright/test";
import type { FakeFile } from "../src/core/chat/fake-core";
import { input, send, thread } from "./fake-app";
import { asked, toolCore } from "./tool-core";

const attach = (page: Page) => page.getByRole("button", { name: "แนบไฟล์" });
const chips = (page: Page) => page.locator(".cbox").getByRole("list", { name: "ไฟล์ที่แนบ" });

/** What the core's file box hands over at the next press. */
async function pick(page: Page, file: FakeFile) {
  await page.evaluate((next) => void window.__fake.picks.push(next), file);
  await attach(page).click();
}
const bodies = async (page: Page) =>
  (await asked(page, "provider_request")).flatMap((a) => (a.request.body ? [a.request.body as string] : []));

for (const width of [1440, 1024])
  test(`FR-CTX-09_TC-CTX-009_chips_above_the_box_then_on_the_sent_question_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await toolCore(page, { models: ["big"], script: [{ pieces: ["อ่านแล้ว"] }] });
    await expect(attach(page)).toBeVisible();

    await pick(page, { name: "รายงานประจำไตรมาสฉบับเต็มของฝ่ายปฏิบัติการ.txt", text: "บรรทัดสุดท้าย" });
    await pick(page, { name: "notes.md", text: "ไม่เอา" });
    await chips(page).getByRole("button", { name: "เอา notes.md ออก" }).click();
    await expect(chips(page).getByRole("listitem")).toHaveCount(1);
    await input(page).fill("สรุปไฟล์นี้");
    await page.screenshot({ path: `test-results/20c-chips-${width}.png` });

    await send(page).click();

    await expect(thread(page)).toContainText("อ่านแล้ว");
    await expect(thread(page).locator(".msg.me .chip")).toHaveText("รายงานประจำไตรมาสฉบับเต็มของฝ่ายปฏิบัติการ.txt");
    await expect(chips(page)).toHaveCount(0);
    const [body] = await bodies(page);
    expect(body).toContain("บรรทัดสุดท้าย");
    expect(body).not.toContain("ไม่เอา");
    await page.screenshot({ path: `test-results/20c-sent-${width}.png` });
  });

for (const [code, testCase, words] of [
  [
    "attachment_secret",
    "039",
    "แนบไม่ได้: ไฟล์นี้เป็นไฟล์ความลับที่ระบบไม่อ่านเสมอ — เลือกไฟล์อื่น หรือคัดลอกเฉพาะส่วนที่ต้องการวางเอง",
  ],
  [
    "attachment_outside",
    "038",
    "แนบ plan.txt ไม่ได้ — ไฟล์อยู่นอกโฟลเดอร์ที่อนุญาต ให้สิทธิ์โฟลเดอร์ก่อนที่ โฟลเดอร์และสิทธิ์ไฟล์",
  ],
])
  test(`FR-CTX-09_TC-CTX-${testCase}_a_refused_file_says_why_and_is_not_attached`, async ({ page }) => {
    await page.setViewportSize({ width: 1024, height: 900 });
    await toolCore(page, { models: ["big"] });
    await expect(attach(page)).toBeVisible();

    await pick(page, { name: "plan.txt", text: "private", refused: code });

    await expect(page.getByRole("alert")).toHaveText(words);
    await expect(chips(page)).toHaveCount(0);
    expect(await bodies(page)).toEqual([]);
    await page.screenshot({ path: `test-results/20c-refused-${testCase}.png` });
  });
