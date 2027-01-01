import { expect, test, type Page } from "@playwright/test";
import { input, send, thread } from "./fake-app";
import { toolCore } from "./tool-core";

const queue = (page: Page) => page.getByRole("region", { name: "คิวข้อความของแชตนี้" });
const items = (page: Page) => queue(page).getByRole("listitem");
const words = (page: Page) => queue(page).locator(".r12q-t");
const enqueue = (page: Page) => page.getByRole("button", { name: "เข้าคิว" });
const release = (page: Page) =>
  page.evaluate(() => {
    window.__fake.provider.isHeld = false;
    window.__fake.release();
  });

/** Round A is answering and B is queued behind it. */
async function queuedBehindA(page: Page) {
  await toolCore(page);
  await page.evaluate(() => void (window.__fake.provider.isHeld = true));
  await input(page).fill("ข้อ A");
  await send(page).click();
  await input(page).fill("ข้อ B");
  await enqueue(page).click();
}

test("FR-QUEUE-01_TC-QUEUE-001_002_the_box_stays_open_and_sending_queues", async ({ page }) => {
  await queuedBehindA(page);
  await expect(input(page)).toHaveValue("");

  await input(page).fill("ข้อ C");
  await input(page).press("Control+Enter");

  await expect(words(page)).toHaveText(["ข้อ B", "ข้อ C"]);
  await expect(queue(page).locator(".r12q-ti b")).toHaveText("คิว 2/20");
  await expect(items(page).first()).toContainText("llama3");
  await expect(items(page).first()).toContainText("ระวัง: สมดุล");
  await expect(input(page)).toHaveValue("");
});

test("FR-QUEUE-03_TC-QUEUE-007_008_edit_remove_keyboard_and_drag_reorder", async ({ page }) => {
  await queuedBehindA(page);
  for (const text of ["ข้อ C", "ข้อ D"]) {
    await input(page).fill(text);
    await input(page).press("Control+Enter");
  }
  await expect(items(page)).toHaveCount(3);

  await queue(page).getByRole("button", { name: "แก้รายการที่ 1" }).click();
  await queue(page).getByRole("textbox").fill("ข้อ B ใหม่");
  await queue(page).getByRole("textbox").press("Enter");
  await queue(page).getByRole("button", { name: "ลบรายการที่ 2 ออกจากคิว" }).click();
  await expect(words(page)).toHaveText(["ข้อ B ใหม่", "ข้อ D"]);
  await items(page).nth(1).focus();
  await page.keyboard.press("Alt+ArrowUp");

  await expect(words(page)).toHaveText(["ข้อ D", "ข้อ B ใหม่"]);
  await expect(items(page).first()).toBeFocused();
  await expect(queue(page).getByRole("status")).toHaveText("ย้ายไปลำดับที่ 1 จาก 2");
  await items(page)
    .nth(1)
    .dragTo(items(page).first(), { targetPosition: { x: 20, y: 3 } });
  await expect(words(page)).toHaveText(["ข้อ B ใหม่", "ข้อ D"]);

  await queue(page).getByRole("button", { name: "หยุดคิว" }).click();
  await release(page);
  await expect(queue(page)).toContainText("คิวหยุด: คุณกดหยุดคิวไว้");
  await expect(thread(page)).not.toContainText("ข้อ B ใหม่");
  await queue(page).getByRole("button", { name: "ทำต่อคิว" }).click();
  await expect(thread(page)).toContainText("ข้อ D");
  await expect(queue(page)).toBeHidden();
});

test("FR-QUEUE-03_TC-QUEUE-009_the_item_being_sent_is_locked_with_why", async ({ page }) => {
  await queuedBehindA(page);
  await expect(items(page)).toHaveCount(1);

  await page.evaluate(() => {
    window.__fake.release();
  });

  await expect(items(page).first()).toContainText("กำลังส่ง · แก้ไม่ได้");
  await expect(queue(page).getByRole("button", { name: "แก้รายการที่ 1" })).toBeDisabled();
  await expect(queue(page).getByRole("button", { name: "ลบรายการที่ 1 ออกจากคิว" })).toBeDisabled();
});

test("FR-QUEUE-04_TC-QUEUE-022_a_stopped_round_holds_the_queue", async ({ page }) => {
  await queuedBehindA(page);
  await expect(items(page)).toHaveCount(1);
  await page.waitForTimeout(500);

  await page.getByRole("button", { name: "หยุด", exact: true }).click();

  await expect(queue(page)).toContainText("คิวหยุด: คุณกดหยุดรอบก่อนหน้า");
  await expect(queue(page).getByRole("button", { name: "ทำต่อคิว" })).toBeVisible();
  await expect(items(page)).toHaveCount(1);
});

test("FR-QUEUE-06_TC-QUEUE-018_a_full_queue_keeps_the_typed_words", async ({ page }) => {
  await queuedBehindA(page);
  for (let n = 2; n <= 20; n++) {
    await input(page).fill(`ข้อ ${n}`);
    await input(page).press("Control+Enter");
    await expect(items(page)).toHaveCount(n);
  }

  await input(page).fill("ข้อ 21");
  await enqueue(page).click();

  await expect(page.getByRole("alert").filter({ hasText: "คิวเต็ม (สูงสุด 20 รายการ)" })).toBeVisible();
  await expect(input(page)).toHaveValue("ข้อ 21");
  await expect(items(page)).toHaveCount(20);
});

test("FR-QUEUE-01_a_double_press_queues_once", async ({ page }) => {
  await toolCore(page);
  await page.evaluate(() => void (window.__fake.provider.isHeld = true));
  await input(page).fill("ข้อ A");
  await send(page).click();
  await input(page).fill("ข้อ B");

  await enqueue(page).dblclick();

  await expect(items(page)).toHaveCount(1);
  await page.waitForTimeout(300);
  await expect(items(page)).toHaveCount(1);
});

test("FR-QUEUE-02_no_hold_is_shown_between_a_good_end_and_the_next_send", async ({ page }) => {
  await queuedBehindA(page);
  await expect(items(page)).toHaveCount(1);
  await page.evaluate(() => {
    const seen = window as unknown as { __held: boolean };
    const look = () => (seen.__held ||= !!document.querySelector(".r12q-why"));
    new MutationObserver(look).observe(document.body, { subtree: true, childList: true });
  });

  await release(page);
  await expect(queue(page)).toBeHidden();

  expect(await page.evaluate(() => (window as unknown as { __held?: boolean }).__held)).toBeFalsy();
});

test("FR-QUEUE-03_TC-QUEUE-007_a_refused_edit_keeps_the_words_and_says_why", async ({ page }) => {
  await queuedBehindA(page);
  await queue(page).getByRole("button", { name: "แก้รายการที่ 1" }).click();
  await queue(page).getByRole("textbox").fill("ข้อความที่แก้แล้ว");
  await page.evaluate(() => void (window.__fake.fail.queue_update = "queue_text_too_long"));

  await queue(page).getByRole("textbox").press("Enter");

  await expect(queue(page).getByRole("alert")).toContainText("ยาวเกิน 100,000 ตัวอักษร");
  await expect(queue(page).getByRole("textbox")).toHaveValue("ข้อความที่แก้แล้ว");
});

test("FR-QUEUE-03_TC-QUEUE-009_the_words_stay_when_the_item_left_before_saving", async ({ page }) => {
  await queuedBehindA(page);
  await queue(page).getByRole("button", { name: "แก้รายการที่ 1" }).click();
  await queue(page).getByRole("textbox").fill("ข้อความที่แก้ไม่ทัน");

  await release(page);

  await expect(queue(page).getByRole("alert")).toContainText("ถูกส่งไปแล้ว");
  await expect(queue(page).getByRole("textbox")).toHaveValue("ข้อความที่แก้ไม่ทัน");
  await queue(page).getByRole("button", { name: "ปิด" }).click();
  await expect(queue(page)).toBeHidden();
});

test("FR-QUEUE-03_the_kept_words_are_not_replaced_by_another_edit", async ({ page }) => {
  await queuedBehindA(page);
  for (const text of ["ข้อ C", "ข้อ D"]) {
    await input(page).fill(text);
    await input(page).press("Control+Enter");
  }
  await expect(items(page)).toHaveCount(3);
  await queue(page).getByRole("button", { name: "แก้รายการที่ 1" }).click();
  await queue(page).getByRole("textbox").fill("ข้อความที่แก้ไม่ทัน");
  // B goes and is held open, so C and D still wait.
  await page.evaluate(() => window.__fake.release());
  await expect(queue(page).getByRole("alert")).toContainText("ถูกส่งไปแล้ว");

  await items(page).last().focus();
  await page.keyboard.press("F2");

  await expect(queue(page).getByRole("textbox")).toHaveValue("ข้อความที่แก้ไม่ทัน");
  const edit = queue(page)
    .getByRole("button", { name: /^แก้รายการที่/ })
    .last();
  await expect(edit).toBeDisabled();
  await queue(page).getByRole("button", { name: "ปิด" }).click();
  await expect(edit).toBeEnabled();
});

test("FR-QUEUE-03_a_refusal_does_not_stay_over_an_empty_queue", async ({ page }) => {
  await queuedBehindA(page);
  await page.evaluate(() => void (window.__fake.fail.queue_remove = "queue_item_locked"));
  await queue(page).getByRole("button", { name: "ลบรายการที่ 1 ออกจากคิว" }).click();
  await expect(queue(page).getByRole("alert")).toBeVisible();

  await release(page);

  await expect(queue(page)).toBeHidden();
});

test("FR-QUEUE-03_a_refused_remove_says_why_where_it_is_seen", async ({ page }) => {
  await queuedBehindA(page);
  await page.evaluate(() => void (window.__fake.fail.queue_remove = "queue_item_locked"));

  await queue(page).getByRole("button", { name: "ลบรายการที่ 1 ออกจากคิว" }).click();

  await expect(queue(page).getByRole("alert")).toContainText("รายการนี้กำลังส่ง");
});

test("FR-QUEUE-04_resume_asks_about_the_summary_and_the_item_is_sent", async ({ page }) => {
  const long = (name: string) => `${name} ${"word ".repeat(2400)}`;
  const turns = ["one", "two", "three", "four"].map((name) => ({ pieces: [long(name)] }));
  const script = [...turns, { pieces: ["the summary"] }, { pieces: ["queued answer"] }];
  await toolCore(page, { models: ["big", "small"], windows: { small: 8000 }, script });
  const pick = async (model: RegExp) => {
    await page.locator("#model-pick").click();
    await page.getByRole("menuitemradio", { name: model }).click();
  };
  await pick(/^big/);
  for (const text of ["q1", "q2", "q3"]) {
    await input(page).fill(text);
    await send(page).click();
    await expect(send(page)).toBeVisible();
  }
  await page.evaluate(() => void (window.__fake.provider.isHeld = true));
  await input(page).fill("q4");
  await send(page).click();
  await pick(/^small/);
  await input(page).fill("q5 in the queue");
  await enqueue(page).click();
  await release(page);
  await expect(queue(page)).toContainText("ยาวเกินโมเดลของรายการถัดไป");

  await queue(page).getByRole("button", { name: "ทำต่อคิว" }).click();
  const dialog = page.getByRole("dialog", { name: "โมเดลนี้รับบริบทได้น้อยกว่า" });
  await dialog.getByRole("button", { name: "ตกลง" }).click();

  await expect(thread(page)).toContainText("queued answer");
  await expect(queue(page)).toBeHidden();
});

const SHOTS = "../_to_delete/2027-01-01-row65";
for (const width of [1440, 1024]) {
  test(`FR-QUEUE-03_queue_looks_at_${width}`, async ({ page }) => {
    const shot = (state: string) => page.screenshot({ path: `${SHOTS}/queue-${state}-${width}.png` });
    await page.setViewportSize({ width, height: 800 });
    await queuedBehindA(page);
    await input(page).fill("สรุปทั้งหมดเป็นข้อความ commit ที่อ่านแล้วเข้าใจว่าแก้อะไรไปบ้างและเพราะอะไร");
    await input(page).press("Control+Enter");
    await expect(items(page)).toHaveCount(2);
    await shot("waiting");
    await queue(page).getByRole("button", { name: "แก้รายการที่ 2" }).click();
    await page.evaluate(() => void (window.__fake.fail.queue_update = "queue_text_too_long"));
    await queue(page).getByRole("textbox").press("Enter");
    await expect(queue(page).getByRole("alert")).toBeVisible();
    await shot("editing-refused");
    await queue(page).getByRole("button", { name: "ยกเลิก" }).click();
    await page.waitForTimeout(500);
    await page.getByRole("button", { name: "หยุด", exact: true }).click();
    await expect(queue(page)).toContainText("คิวหยุด");
    await shot("held");
  });
}
