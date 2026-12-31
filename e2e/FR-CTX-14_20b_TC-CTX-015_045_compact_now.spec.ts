import { expect, test, type Page } from "@playwright/test";
import { input, send, thread } from "./fake-app";
import { asked, toolCore } from "./tool-core";

const long = (name: string) => `${name} ${"word ".repeat(2400)}`;
const dialog = (page: Page) => page.getByRole("dialog", { name: "ย่อบริบทตอนนี้" });
const panel = (page: Page) => page.getByRole("complementary", { name: "ภาพรวม", exact: true });
const compact = (page: Page) => panel(page).getByRole("button", { name: "ย่อบริบทตอนนี้" });

async function ask(page: Page, text: string) {
  await input(page).fill(text);
  await send(page).click();
}
async function openLedger(page: Page) {
  if (!(await panel(page).isVisible()))
    await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  await panel(page).getByRole("button", { name: "รายละเอียด" }).click();
  await panel(page).getByText("บริบทที่ใช้อยู่").click();
}
async function longChat(page: Page, script: object[]) {
  const turns = ["one", "two", "three"].map((name) => ({ pieces: [long(name)] }));
  await toolCore(page, { models: ["big"], script: [...turns, ...script] });
  for (const [i, name] of ["one", "two", "three"].entries()) {
    await ask(page, `q${i + 1}`);
    await expect(thread(page).locator(".msg:not(.me)").nth(i)).toContainText(`${name} word`);
    await expect(send(page)).toBeVisible();
  }
  await openLedger(page);
}
const sent = async (page: Page) =>
  (await asked(page, "provider_request"))
    .flatMap((a) => (a.request.body ? [JSON.stringify(JSON.parse(a.request.body).messages)] : []))
    .slice(3);

for (const width of [1440, 1024])
  test(`FR-CTX-14_TC-CTX-015_numbers_first_then_a_summary_that_can_be_taken_back_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await longChat(page, [{ pieces: ["the summary"] }, { pieces: ["four"] }, { pieces: ["five"] }]);

    await compact(page).click();
    await expect(dialog(page)).toContainText(/≈ [\d.]+kก่อนย่อ/);
    await expect(dialog(page)).toContainText(/≈ [\d.]+kหลังย่อ/);
    await expect(dialog(page)).toContainText("ข้อความเก่าสุด 4 ข้อความ");
    await expect(dialog(page)).toContainText("big · Ollama");
    await page.screenshot({ path: `test-results/20b-dialog-${width}.png` });
    expect(await sent(page)).toEqual([]);

    await dialog(page).getByRole("button", { name: "ยืนยันย่อ" }).click();
    await expect(panel(page).getByText(/^ย่อแล้วจาก ≈/)).toBeVisible();
    await page.screenshot({ path: `test-results/20b-done-${width}.png` });
    await ask(page, "q4");
    await expect(thread(page)).toContainText("four");
    await expect(thread(page)).toContainText("one word");

    await expect(send(page)).toBeVisible();
    await panel(page).getByRole("button", { name: "คืนต้นฉบับ" }).click();
    await expect(panel(page).getByText(/^คืนต้นฉบับแล้ว/)).toBeVisible();
    await ask(page, "q5");
    await expect(thread(page)).toContainText("five");
    const [, withSummary, whole] = await sent(page);
    expect(withSummary).toContain("the summary");
    expect(withSummary).not.toContain("one word");
    expect(whole).toContain("one word");
  });

test("FR-CTX-14_TC-CTX-045_cancelling_sends_nothing_and_replaces_nothing", async ({ page }) => {
  await longChat(page, [{ pieces: ["four"] }]);
  await compact(page).click();
  await dialog(page).getByRole("button", { name: "ยกเลิก" }).click();

  await expect(dialog(page)).toHaveCount(0);
  await expect(compact(page)).toBeFocused();
  expect(await sent(page)).toEqual([]);
  expect(await asked(page, "compaction_save_by_user")).toEqual([]);
  await ask(page, "q4");
  await expect(thread(page)).toContainText("four");
  expect((await sent(page))[0]).toContain("one word");
});

test("FR-CTX-14_a_short_chat_says_why_it_is_not_worth_it", async ({ page }) => {
  await toolCore(page, { models: ["big"], script: [{ pieces: ["hello"] }] });
  await ask(page, "hi");
  await expect(thread(page)).toContainText("hello");
  await openLedger(page);
  await expect(compact(page)).toBeDisabled();
  await expect(panel(page).getByText("แชตนี้ยังสั้น ยังไม่คุ้มที่จะย่อ")).toBeVisible();
});
