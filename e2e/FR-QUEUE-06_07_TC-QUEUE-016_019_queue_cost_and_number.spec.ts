import { expect, test, type Page } from "@playwright/test";
import { input, send, thread } from "./fake-app";
import { toolCore, type ToolSetup } from "./tool-core";
import { goTo } from "./tool-screens";

const queue = (page: Page) => page.getByRole("region", { name: "คิวข้อความของแชตนี้" });
const cost = (page: Page) => queue(page).locator(".r12q-cost");
const headerCount = (page: Page) => page.locator(".hhead .r12-qc");
const card = (page: Page) => page.getByRole("article").locator(".r12-qc");
const baht = async (page: Page) => Number((await cost(page).innerText()).match(/฿([\d.]+)/)![1]);

async function queuedBehindA(page: Page, texts: string[], setup: ToolSetup = {}) {
  await toolCore(page, setup);
  await page.evaluate(() => void (window.__fake.provider.isHeld = true));
  await input(page).fill("ข้อ A");
  await send(page).click();
  for (const text of texts) {
    await input(page).fill(text);
    await page.getByRole("button", { name: "เข้าคิว" }).click();
    await expect(input(page)).toHaveValue("");
  }
}

async function pickModel(page: Page, model: string) {
  await page.getByRole("button", { name: /^โมเดล ตอนนี้/ }).click();
  await page.getByRole("menuitemradio", { name: new RegExp(`^${model}`) }).click();
}

for (const width of [1440, 1024]) {
  test(`FR-QUEUE-06_TC-QUEUE-016_the_header_estimates_the_queue_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const long = "a".repeat(4000);
    await queuedBehindA(page, [long], {
      models: ["cheap", "dear"],
      prices: [
        { model: "cheap", inMicros: 1_000_000, outMicros: 1_000_000 },
        { model: "dear", inMicros: 10_000_000, outMicros: 10_000_000 },
      ],
    });
    await expect(cost(page)).toContainText("≈ ฿0.04 รวม");
    await pickModel(page, "dear");
    for (const text of [long, long]) {
      await input(page).fill(text);
      await page.getByRole("button", { name: "เข้าคิว" }).click();
      await expect(input(page)).toHaveValue("");
    }
    await expect(cost(page)).toHaveAttribute("title", /ค่าใช้จ่ายประมาณ.*ไม่รวมคำตอบ/);
    await expect(cost(page)).toBeVisible();
    const three = await baht(page);

    await queue(page).getByRole("button", { name: "ลบรายการที่ 3 ออกจากคิว" }).click();

    await expect.poll(() => baht(page)).toBeLessThan(three);
  });

  test(`FR-QUEUE-07_TC-QUEUE-019_the_chat_header_and_its_card_say_the_same_number_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await queuedBehindA(page, ["ข้อ B", "ข้อ C"]);
    await expect(headerCount(page)).toHaveText("คิว 2");
    await goTo(page, "งานที่กำลังทำ");
    await expect(card(page)).toHaveText("คิว 2");

    // Round A ends; B goes and is held open.
    await page.evaluate(() => window.__fake.release());

    await expect(card(page)).toHaveText("คิว 1");
    await page.getByRole("button", { name: "เปิดแชต" }).click();
    await expect(thread(page)).toContainText("ข้อ B");
    await expect(headerCount(page)).toHaveText("คิว 1");
  });

  test(`FR-QUEUE-07_TC-QUEUE-019_after_a_restart_a_held_queue_is_on_the_jobs_page_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await toolCore(page, { held: { title: "งานที่ค้างไว้", texts: ["ข้อ B", "ข้อ C"] } });
    await goTo(page, "งานที่กำลังทำ");
    const waiting = page.getByRole("region", { name: "แชตที่มีคิวรออยู่" });

    await expect(waiting).toContainText("งานที่ค้างไว้");
    await expect(waiting.locator(".r12-qc")).toHaveText("คิว 2 · หยุดไว้");
    await expect(waiting).toContainText("ถึงตาคุณ — กด “ทำต่อคิว” ในแชต");
    await waiting.getByRole("button", { name: "เปิดแชต งานที่ค้างไว้", exact: true }).click();

    await expect(headerCount(page)).toHaveText("คิว 2 · หยุดไว้");
    await expect(queue(page).getByRole("button", { name: "ทำต่อคิว" })).toBeVisible();
  });
}

const countsRead = (page: Page, isBroken: boolean) =>
  page.evaluate((flag) => void Object.assign(window, { isCountsBroken: flag }), isBroken);

test("FR-QUEUE-03_TC-QUEUE-009_one_number_while_an_item_is_being_sent", async ({ page }) => {
  await queuedBehindA(page, ["ข้อ B", "ข้อ C"]);

  await page.evaluate(() => window.__fake.release());

  await expect(queue(page).locator(".r12q-ti b")).toHaveText("คิว 1/20 · กำลังส่ง 1");
  await expect(headerCount(page)).toHaveText("คิว 1");
});

test("FR-QUEUE-07_TC-QUEUE-019_counts_not_read_are_never_shown_as_no_work", async ({ page }) => {
  await page.addInitScript(() => void Object.assign(window, { isCountsBroken: true }));
  await toolCore(page, { held: { title: "งานที่ค้างไว้", texts: ["ข้อ B"] } });
  await goTo(page, "งานที่กำลังทำ");
  await expect(page.getByRole("alert")).toContainText("อ่านสถานะงานไม่ได้");
  await expect(page.getByText("ยังไม่มีงานที่ทำอยู่")).toBeHidden();

  await countsRead(page, false);
  await page.getByRole("button", { name: "ลองอีกครั้ง" }).click();

  await expect(page.getByRole("region", { name: "แชตที่มีคิวรออยู่" })).toContainText("งานที่ค้างไว้");
});

test("FR-QUEUE-07_TC-QUEUE-019_a_job_still_shows_when_the_counts_are_not_read", async ({ page }) => {
  await page.addInitScript(() => void Object.assign(window, { isCountsBroken: true }));
  await toolCore(page);
  await input(page).fill("ข้อ A");
  await send(page).click();
  await goTo(page, "งานที่กำลังทำ");
  await expect(page.getByRole("article")).toBeVisible();
  await expect(page.getByRole("alert")).toContainText("คิวที่รออยู่");

  await countsRead(page, false);
  await page.getByRole("button", { name: "ลองอ่านอีกครั้ง" }).click();

  await expect(page.getByRole("alert")).toBeHidden();
});

test("FR-QUEUE-07_TC-QUEUE-019_a_chat_older_than_the_list_keeps_its_title", async ({ page }) => {
  await toolCore(page, { held: { title: "งานเก่ามาก", texts: ["ข้อ B"], isUnlisted: true } });
  await goTo(page, "งานที่กำลังทำ");
  await page.getByRole("button", { name: "เปิดแชต งานเก่ามาก", exact: true }).click();
  await expect(page.locator(".hhead .r12-hq b")).toHaveText("งานเก่ามาก");

  await queue(page).getByRole("button", { name: "ลบรายการที่ 1 ออกจากคิว" }).click();

  await expect(headerCount(page)).toBeHidden();
  await expect(page.locator(".hhead .r12-hq b")).toHaveText("งานเก่ามาก");
});

test("FR-QUEUE-06_TC-QUEUE-018_a_full_queue_says_so_while_one_is_being_sent", async ({ page }) => {
  const title = page.getByRole("region", { name: "คิวข้อความของแชตนี้" }).locator(".r12q-ti b");
  await queuedBehindA(
    page,
    Array.from({ length: 20 }, (_, n) => `ข้อ ${n + 1}`),
  );
  await expect(title).toHaveText("คิว 20/20 · เต็ม");

  await page.evaluate(() => window.__fake.release());

  await expect(title).toHaveText("คิว 19/20 · กำลังส่ง 1 · เต็ม");
});
