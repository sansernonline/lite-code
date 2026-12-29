/** Row 16c: the jobs page says whose turn it is, and the way on after a failure. */
import { expect, test, type Page } from "@playwright/test";
import { addOllama, calls, fakeCore, input, rail, send, thread } from "./fake-app";
import { asked, settle, toolCore, write } from "./tool-core";

const openRun = async (page: Page) => {
  await rail(page).getByRole("button", { name: "เพิ่มเติม" }).click();
  await page.getByRole("dialog", { name: "หน้าทั้งหมด" }).getByRole("button", { name: "งานที่กำลังทำ" }).click();
  await expect(page.getByRole("heading", { name: "งานที่กำลังทำ" })).toBeVisible();
};
const job = (page: Page, title: string) => page.getByRole("article", { name: title });
const newChat = (page: Page) =>
  rail(page)
    .getByRole("button", { name: /^แชตใหม่/ })
    .click();
const ask = async (page: Page, text: string) => {
  await input(page).fill(text);
  await send(page).click();
};
const provider = (page: Page, patch: object) =>
  page.evaluate((next) => void Object.assign(window.__fake.provider, next), patch);
const turns = async (page: Page) => (await asked(page, "turn_begin")).length;

/** One chat answered, one waiting for a yes, one still being answered. */
async function threeJobs(page: Page) {
  await toolCore(page, { asks: ["fs_write"] });
  await ask(page, "งานเสร็จ");
  await expect(thread(page)).toContainText("สวัสดีครับ");
  await newChat(page);
  await provider(page, { script: [{ calls: [write("c1")] }] });
  await ask(page, "งานรอคุณ");
  await expect(page.getByRole("group", { name: "คำขออนุญาต" })).toBeVisible();
  await newChat(page);
  await provider(page, { isHeld: true });
  await ask(page, "งานกำลังทำ");
  await expect(thread(page)).toContainText("สวัสดีครับ");
  await openRun(page);
}

/** A failed answer beside one that is still arriving. */
async function failedBesideRunning(page: Page) {
  await toolCore(page);
  await provider(page, { isHeld: true });
  await ask(page, "งานกำลังทำ");
  await expect(thread(page)).toContainText("สวัสดีครับ");
  await newChat(page);
  await provider(page, { isHeld: false, status: 500 });
  await ask(page, "งานพัง");
  await expect(thread(page)).toContainText("ปลายทางขัดข้อง");
  await provider(page, { status: 200 });
  await openRun(page);
}

test("FR-EASE-05_TC-EASE-006_each_job_says_whose_turn_it_is_and_the_waiting_one_is_on_top", async ({ page }) => {
  await threeJobs(page);

  const cards = page.getByRole("article");

  await expect(cards).toHaveCount(3);
  await expect(cards.first()).toHaveAccessibleName("งานรอคุณ");
  await expect(job(page, "งานรอคุณ")).toContainText("ถึงตาคุณ — มีคำขอ “ขอเขียนไฟล์”");
  await expect(job(page, "งานรอคุณ").locator(".still")).toHaveCount(1);
  await expect(job(page, "งานกำลังทำ")).toContainText("โมเดลกำลังตอบ — คุณยังไม่ต้องทำอะไร");
  await expect(job(page, "งานกำลังทำ").locator(".pulse")).toHaveCount(1);
  await expect(job(page, "งานเสร็จ")).toContainText("ตอบเสร็จแล้ว");
  await expect(page.locator("main")).not.toContainText("%");
  await expect(page.getByRole("button", { name: /^อนุญาต/ })).toHaveCount(0);
});

test("FR-EASE-05_TC-EASE-006_the_waiting_job_leads_to_its_request", async ({ page }) => {
  await threeJobs(page);

  await job(page, "งานรอคุณ").getByRole("button", { name: "ไปตอบคำขอ" }).click();

  await expect(page.getByRole("article")).toContainText("note.txt");
});

test("FR-EASE-05_TC-EASE-006_stopping_one_job_leaves_the_others", async ({ page }) => {
  await threeJobs(page);
  await settle(page);

  await job(page, "งานกำลังทำ").getByRole("button", { name: "หยุดงานนี้" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "หยุดงานนี้" }).click();

  await expect(job(page, "งานกำลังทำ")).toContainText("หยุดตามที่คุณสั่ง — เก็บส่วนที่ได้ไว้ให้");
  await expect(job(page, "งานรอคุณ")).toContainText("ถึงตาคุณ — มีคำขอ");
  await expect(job(page, "งานรอคุณ").getByRole("button", { name: "หยุดงานนี้" })).toBeVisible();
});

test("FR-EASE-07_TC-EASE-010_a_failure_says_what_failed_what_still_works_and_the_way_on", async ({ page }) => {
  await failedBesideRunning(page);

  const failed = job(page, "งานพัง");

  await expect(failed).toContainText("คำตอบจากบัญชี Ollama ไม่สำเร็จ: ปลายทางขัดข้อง");
  await expect(failed).toContainText("งานในแชตอื่นไม่ถูกหยุด");
  await expect(failed.getByRole("button", { name: "ลองใหม่" })).toBeVisible();
  await expect(failed.getByRole("button", { name: "เลือกโมเดลอื่น" })).toBeVisible();
  await expect(job(page, "งานกำลังทำ")).toContainText("โมเดลกำลังตอบ");
});

test("FR-EASE-07_TC-EASE-010_pressing_retry_fast_sends_once", async ({ page }) => {
  await failedBesideRunning(page);
  const before = await turns(page);

  // Two presses before the screen can redraw.
  await job(page, "งานพัง")
    .getByRole("button", { name: "ลองใหม่" })
    .evaluate((button: HTMLButtonElement) => {
      button.click();
      button.click();
    });

  await expect(thread(page)).toContainText("สวัสดีครับ");
  await settle(page);
  expect(await turns(page)).toBe(before + 1);
});

test("FR-EASE-07_TC-EASE-010_a_retry_with_no_model_is_not_sent_later", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await newChat(page);
  await page.evaluate(() => void ((window as any).__config.status = 500));
  await ask(page, "งานพัง");
  await expect(thread(page)).toContainText("ปลายทางขัดข้อง");
  await page.evaluate(() => void ((window as any).__config.status = 200));
  await rail(page)
    .getByRole("button", { name: /^การเชื่อมต่อ:/ })
    .click();
  await page.getByRole("button", { name: "จัดการ Ollama" }).click();
  await page.getByRole("button", { name: "เอาออก Ollama" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "เอาออก" }).click();
  await openRun(page);

  await job(page, "งานพัง").getByRole("button", { name: "ลองใหม่" }).click();
  await expect(page.locator("main")).toContainText("ข้อความที่พิมพ์ไว้ยังอยู่");
  await addOllama(page);
  await rail(page).getByRole("button", { name: "งานพัง" }).click();
  await settle(page);

  expect((await calls(page)).filter((name) => name === "turn_begin")).toHaveLength(1);
});

test("FR-EASE-05_TC-EASE-006_a_job_says_it_was_read_once_its_chat_was_opened", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await newChat(page);
  await page.evaluate(() => void ((window as any).__config.held = ["brain_run"]));
  await ask(page, "งานเบื้องหลัง");
  await openRun(page);
  await expect(job(page, "งานเบื้องหลัง")).toContainText("กำลังเตรียมข้อความ ยังไม่ได้ส่งให้โมเดล");
  await page.evaluate(() => (window as any).__release());
  await expect(job(page, "งานเบื้องหลัง")).toContainText("ตอบเสร็จแล้ว — ถึงตาคุณเปิดอ่าน");

  await job(page, "งานเบื้องหลัง").getByRole("button", { name: "เปิดแชต" }).click();
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
  await openRun(page);

  await expect(job(page, "งานเบื้องหลัง")).toContainText("คุณเปิดอ่านแล้ว");
});

test("FR-EASE-07_TC-EASE-010_a_retry_on_an_unread_chat_is_not_sent_when_it_is_read_later", async ({ page }) => {
  await failedBesideRunning(page);
  const before = await turns(page);
  await page.evaluate(() => void (window.__fake.fail.message_list = "db_failed"));
  const chat = rail(page).getByRole("button", { name: "งานพัง" });
  await chat.click();
  await expect(page.getByRole("button", { name: "ลองอีกครั้ง" })).toBeVisible();
  await openRun(page);

  await job(page, "งานพัง").getByRole("button", { name: "ลองใหม่" }).click();
  await expect(page.getByRole("button", { name: "ลองอีกครั้ง" })).toBeVisible();
  await page.evaluate(() => void delete window.__fake.fail.message_list);
  await page.getByRole("button", { name: "ลองอีกครั้ง" }).click();
  await expect(thread(page)).toContainText("งานพัง");
  await settle(page);

  expect(await turns(page)).toBe(before);
});

test("FR-EASE-07_TC-EASE-010_another_model_opens_the_chat_with_the_model_list", async ({ page }) => {
  await failedBesideRunning(page);
  const before = await turns(page);

  await job(page, "งานพัง").getByRole("button", { name: "เลือกโมเดลอื่น" }).click();

  await expect(page.getByRole("menu", { name: "โมเดล" })).toBeVisible();
  await expect(thread(page)).toContainText("งานพัง");
  expect(await turns(page)).toBe(before);
});

test("FR-EASE-05_TC-EASE-006_a_stop_during_mini_brain_says_nothing_was_sent", async ({ page }) => {
  await fakeCore(page);
  await addAndSendHeld(page);
  await openRun(page);
  await settle(page);

  await job(page, "ถามค้าง").getByRole("button", { name: "หยุดงานนี้" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "หยุดงานนี้" }).click();

  await expect(job(page, "ถามค้าง")).toContainText("คุณกดหยุดก่อน ข้อความนี้ยังไม่ได้ส่งให้โมเดล");
  expect(await calls(page)).toContain("brain_run");
});

async function addAndSendHeld(page: Page) {
  await addOllama(page);
  await page.evaluate(() => void ((window as any).__config.silent = ["brain_run"]));
  await rail(page)
    .getByRole("button", { name: /^แชตใหม่/ })
    .click();
  await ask(page, "ถามค้าง");
  await expect.poll(async () => await calls(page)).toContain("brain_run");
}

test("FR-EASE-07_TC-EASE-010_no_job_yet_says_so_and_leads_to_the_chat", async ({ page }) => {
  await toolCore(page);
  await openRun(page);

  await expect(page.locator("main")).toContainText("ยังไม่มีงานที่ทำอยู่");
  await expect(page.locator("main")).toContainText("งานที่สั่งไว้จะมาโผล่ที่นี่ พร้อมบอกว่าถึงตาใคร");
  await page.locator("main").getByRole("button", { name: "ไปที่แชต" }).click();
  await expect(input(page)).toBeVisible();
});

test("FR-EASE-07_TC-EASE-010_reading_and_a_list_that_cannot_be_read_have_their_own_words", async ({ page }) => {
  await fakeCore(page, { held: ["conversation_list"] });
  await openRun(page);
  await expect(page.locator("main")).toContainText("กำลังอ่านข้อมูล");

  await page.evaluate(() => {
    const w = window as any;
    w.__config.held = [];
    w.__config.fail.conversation_list = "db_failed";
    w.__release();
  });
  await page.evaluate(() => window.dispatchEvent(new Event("lite-code:data-imported")));

  await expect(page.locator("main").getByRole("alert")).toContainText("อ่านสถานะงานไม่ได้");
  await expect(page.locator("main").getByRole("alert")).toContainText("งานที่กำลังทำไม่ได้หยุดไปด้วย");
  await expect(page.locator("main").getByRole("button", { name: "ลองอีกครั้ง" })).toBeVisible();
});

const SPEND =
  "อ่านยอดค่าใช้จ่ายไม่ได้ เพราะต่อบัญชี yolo1 ไม่ติด — งานที่กำลังทำไม่กระทบ แค่ตัวเลขค่าใช้จ่ายยังไม่อัปเดต ลองเชื่อมอีกครั้ง หรือดูจากหน้า “ประวัติงาน” แทน";

test("FR-EASE-05_TC-EASE-023_the_simulator_says_the_spend_is_unread_and_the_jobs_go_on", async ({ page }) => {
  await page.goto("/?mock=spend");
  await openRun(page);

  await expect(page.locator("main")).toContainText(SPEND);
  await expect(page.getByRole("article").filter({ hasText: "โมเดลกำลังตอบ" }).first()).toBeVisible();
});

// Screenshots for review, only when a folder is asked for.
const SHOTS = process.env.SHOTS_16C;
for (const width of [1440, 1024])
  test(`FR-EASE-05_TC-EASE-006_screens_${width}`, async ({ page }) => {
    test.skip(!SHOTS, "SHOTS_16C not set");
    await page.setViewportSize({ width, height: 1200 });
    const shot = (name: string) => page.screenshot({ path: `${SHOTS}/${name}-${width}.png`, fullPage: true });
    await toolCore(page, { asks: ["fs_write"] });
    await openRun(page);
    await shot("empty");
    const chat = () => rail(page).getByRole("button", { name: /^แชตใหม่/ });
    const start = async (text: string, patch: object) => {
      await chat().click();
      await provider(page, { isHeld: false, status: 200, ...patch });
      await ask(page, text);
      await settle(page);
    };
    await start("สรุปรายงานยอดขายเดือนนี้", {});
    await start("ตรวจโค้ดหน้าใบเสนอราคา", { status: 500 });
    await start("ร่างอีเมลถึงลูกค้ารายใหม่", { isHeld: true });
    await openRun(page);
    await job(page, "ร่างอีเมลถึงลูกค้ารายใหม่").getByRole("button", { name: "หยุดงานนี้" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "หยุดงานนี้" }).click();
    await start("เขียนไฟล์ตั้งค่าระบบ", { script: [{ calls: [write("c1")] }] });
    await start("แปลคู่มือการใช้งานเป็นภาษาอังกฤษ", { isHeld: true });
    await openRun(page);
    await expect(page.getByRole("article")).toHaveCount(5);
    await shot("jobs");
  });
