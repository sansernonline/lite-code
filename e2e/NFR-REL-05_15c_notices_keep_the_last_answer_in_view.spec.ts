import { expect, test, type Page } from "@playwright/test";
import { addOllama, fakeCore, input, rail, send, thread } from "./fake-app";

const LONG = Array.from({ length: 40 }, (_, i) => `บรรทัดที่ ${i + 1}`).join("\n\n");
const distanceToEnd = (page: Page) =>
  thread(page).evaluate((el) => Math.round(el.scrollHeight - el.scrollTop - el.clientHeight));

/** A long answer that arrived and is still open, with Mini Brain down and the disk about to fail. */
async function longAnswerWithNotice(page: Page) {
  await page.setViewportSize({ width: 1024, height: 768 });
  await fakeCore(page, { brain: { reason: "unreachable" }, isHeld: true, pieces: [LONG] });
  await addOllama(page);
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await input(page).fill("เล่ายาว ๆ");
  await send(page).click();
  await expect(thread(page)).toContainText("บรรทัดที่ 40");
  await expect(page.locator(".brainnote")).toBeVisible();
  await thread(page).evaluate((el) => el.scrollTo({ top: el.scrollHeight }));
  await expect.poll(() => distanceToEnd(page)).toBeLessThanOrEqual(1);
}

/** The answer ends and cannot be stored, so two more notices push the thread up. */
async function failToSave(page: Page) {
  await page.evaluate(() => Object.assign((window as any).__config.fail, { message_save: "db_failed" }));
  await page.waitForTimeout(450);
  await page.getByRole("button", { name: "หยุด", exact: true }).click();
  await expect(page.getByText("มีคำตอบที่ยังไม่ได้บันทึก")).toBeVisible();
}

test("NFR-REL-05_15c_the_end_of_the_answer_stays_in_view_when_notices_appear", async ({ page }) => {
  await longAnswerWithNotice(page);

  await failToSave(page);

  await expect.poll(() => distanceToEnd(page)).toBeLessThanOrEqual(1);
  await expect(
    thread(page)
      .locator(".bub")
      .last()
      .locator("..")
      .getByText(/llama3/)
      .last(),
  ).toBeInViewport();
});

test("NFR-REL-05_15c_a_reader_who_scrolled_up_is_left_there", async ({ page }) => {
  await longAnswerWithNotice(page);
  await thread(page).hover();
  await page.mouse.wheel(0, -600);
  await expect.poll(() => distanceToEnd(page)).toBeGreaterThan(300);
  const before = await thread(page).evaluate((el) => el.scrollTop);

  await failToSave(page);

  await page.waitForTimeout(300);
  expect(await thread(page).evaluate((el) => el.scrollTop)).toBe(before);
});
